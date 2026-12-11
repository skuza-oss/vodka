#!/usr/bin/env python3
"""Build local AMD compute replacements from an existing Vodka shader cache.

The native shaders stay on the user's computer. This tool deliberately does not
include or download game shaders or translated DXIL.
"""

import argparse
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess


NAME = re.compile(r"__([0-9a-f]{16})__[0-9a-f]{8}_Cs\.dxil$")


def pack_cache(cache: Path, packed: Path) -> int:
    count = 0
    with cache.open("rb") as source, packed.open("wb") as target:
        if source.read(8) != b"VICPSHD1":
            raise ValueError(f"{cache} is not a created-shaders.bin cache")
        while length_bytes := source.read(4):
            if len(length_bytes) != 4:
                raise ValueError("truncated shader length")
            length = struct.unpack("<I", length_bytes)[0]
            shader = source.read(length)
            if len(shader) != length:
                raise ValueError(f"truncated shader record {count}")
            target.write(shader)
            count += 1
    return count


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True, help="Vodka pipelines/created-shaders.bin")
    parser.add_argument("--amd-larp", type=Path, required=True, help="larp.exe from an AMD-compatible build")
    parser.add_argument("--amd-replacements", type=Path, required=True, help="that build's shader-replace folder")
    parser.add_argument("--vodka-replacements", type=Path, required=True, help="Vodka's shader-replace folder")
    parser.add_argument("--work-dir", type=Path, required=True, help="folder for temporary inputs, DXIL and log")
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()

    if not args.cache.is_file() or not args.amd_larp.is_file() or not args.amd_replacements.is_dir():
        parser.error("the cache, AMD executable and AMD shader-replace folder must exist")
    if not 1 <= args.jobs <= 32:
        parser.error("--jobs must be between 1 and 32")
    args.work_dir.mkdir(parents=True, exist_ok=True)
    args.vodka_replacements.mkdir(parents=True, exist_ok=True)
    packed = args.work_dir / "cached-shaders.dxbcs"
    dump = args.work_dir / "amd-dxil"
    dump.mkdir(exist_ok=True)
    count = pack_cache(args.cache, packed)
    print(f"Packed {count} cached native shaders", flush=True)

    env = os.environ.copy()
    env["LARP_EMIT_DUMP"] = str(dump)
    env["LARP_SHADER_REPLACE"] = str(args.amd_replacements)
    command = [str(args.amd_larp), "translate", str(packed), "--list", "--jobs", str(args.jobs)]
    log = args.work_dir / "amd-translate.log"
    with log.open("w", encoding="utf-8", errors="replace") as output:
        result = subprocess.run(command, env=env, stdout=output, stderr=subprocess.STDOUT, check=False)
    if result.returncode:
        raise SystemExit(f"AMD translation exited {result.returncode}; see {log}")

    installed = 0
    unmatched = 0
    for shader in dump.glob("*_Cs.dxil"):
        match = NAME.search(shader.name)
        if not match:
            unmatched += 1
            continue
        target = args.vodka_replacements / f"{match.group(1)}.compute.dxil"
        shutil.copy2(shader, target)
        installed += 1
    print(f"Installed {installed} local compute replacements ({unmatched} unmatched); log: {log}")


if __name__ == "__main__":
    main()
