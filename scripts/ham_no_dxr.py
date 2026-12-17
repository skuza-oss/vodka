"""Compile a separate, opt-in set of miss-only kernels from the local HLSL."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "shaders/replace"
BIN = ROOT / "target/ham6"
DEST = BIN / "ham-no-dxr"


def lower(source):
    # Keep the function signatures of the shared shadow include compatible.
    source = re.sub(r"(?:uniform\s+)?RaytracingAccelerationStructure\s+(\w+)\s*"
                    r":\s*register\([^)]*\);", r"static const uint \1 = 0;", source)
    source = re.sub(r"RaytracingAccelerationStructure\s+(\w+)\s*=\s*ResourceDescriptorHeap\[[^\]]+\];",
                    r"uint \1 = 0;", source)
    source = source.replace("RaytracingAccelerationStructure scene,", "uint scene,")
    return re.sub(r"\bRayQuery<[^>]+>", "HamMiss", source)


def build():
    kits = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    dxc = max(kits.glob("*/x64/dxc.exe"))
    base = BIN / "shader-replace"
    if not (base / "2dc364df5d3278b8.compute.dxil").is_file():
        raise RuntimeError("Build cargo --profile ham6 first")
    header = Path(__file__).with_name("ham_miss.hlsli").read_text(encoding="utf8")
    with tempfile.TemporaryDirectory(dir=BIN) as tmp:
        work = Path(tmp)
        output = work / "out"
        output.mkdir()
        common = SOURCE / "trace_shadow_rays.hlsli"
        (work / common.name).write_text(lower(common.read_text(encoding="utf8")), encoding="utf8")
        shaders = sorted(p.with_suffix(".hlsl") for p in SOURCE.glob("*.compute.views"))
        if not shaders:
            raise RuntimeError("No RT kernels found")

        def compile_one(path):
            source = work / path.name
            source.write_text(header + "\n" + lower(path.read_text(encoding="utf-8-sig")), encoding="utf8")
            target = output / path.with_suffix(".dxil").name
            subprocess.run([dxc, "-T", "cs_6_6", "-HV", "2021", "-E", "main", "-O3", "-Qstrip_reflect",
                            "-I", SOURCE, source, "-Fo", target], check=True)
            asm = subprocess.check_output([dxc, "-dumpbin", target])
            if re.search(rb"dx\.op\.(?:.*RayQuery|.*RayInline)|RaytracingAccelerationStructure|Raytracing tier", asm, re.I):
                raise RuntimeError(f"DXR still present in {path.name}")
            if not re.search(rb"dx\.op\.(?:\w*Store|atomic)", asm):
                if path.name.split(".")[0] not in {"0873f80dd84a3c5c", "51ada146938b49a2"}:
                    raise RuntimeError(f"Unexpected kernel without stores: {path.name}")
                # These two shadow passes update their buffer only on a hit.
                # Don't spend time looping over a worklist for no output.
                source.write_text("[WaveSize(32)] [numthreads(32,1,1)] void main() {}\n", encoding="ascii")
                subprocess.run([dxc, "-T", "cs_6_6", "-E", "main", "-Qstrip_reflect",
                                source, "-Fo", target], check=True)
                print(f"Hit-only pass, empty on miss: {path.name}")

        with ThreadPoolExecutor(max_workers=3) as pool:
            list(pool.map(compile_one, shaders))
        for path in base.iterdir():
            if path.suffix in {".dxil", ".interface"} and not (output / path.name).exists():
                shutil.copy2(path, output)
        if DEST.exists():
            stale = {p.name for p in DEST.iterdir()} - {p.name for p in output.iterdir()}
            if stale:
                raise RuntimeError(f"Unexpected files in {DEST}: {stale}")
        DEST.mkdir(exist_ok=True)
        for path in output.iterdir():
            installed = DEST / path.name
            if not installed.exists() or installed.read_bytes() != path.read_bytes():
                path.replace(installed)
        print(f"{len(shaders)} miss kernels verified, {len(list(DEST.glob('*.dxil')))} total shaders")


if __name__ == "__main__":
    build()
