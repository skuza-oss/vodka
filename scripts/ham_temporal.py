"""Build the HAM 1.0, 1.1 and 2.0 temporal GI experiment from the validated Sky set."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "target/ham8/sky/ham-no-dxr"
OUT = ROOT / "target/ham10/temporal/ham-no-dxr"
KERNEL = "34fb51b8a0312e82.compute"


def build(profile="temporal"):
    output = OUT if profile == "temporal" else ROOT / ("target/ham20" if profile == "interior" else "target/ham11") / profile / "ham-no-dxr"
    kits = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    dxc = max(kits.glob("*/x64/dxc.exe"))
    source = ROOT / "shaders/replace" / (KERNEL + ".hlsl")
    files = {p.name for p in BASE.iterdir() if p.is_file()}
    expected = {p.name for p in (ROOT / "target/ham6/ham-no-dxr").iterdir()
                if p.suffix in (".dxil", ".interface")}
    if files != expected or len(files) != 113:
        raise RuntimeError("Incomplete or unexpected Sky set")
    output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        work = Path(tmp)
        dest = work / (KERNEL + ".dxil")
        signatures = []
        for mode in (0, 1):
            subprocess.run([dxc, "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-WX",
                            "-Qstrip_reflect", "-D", f"HAM_TEMPORAL_BLUE={int(mode and profile == 'temporal')}",
                            "-D", f"HAM_SHADOW_FILL={int(mode and profile in ('fill', 'combined'))}",
                            "-D", f"HAM_GLINT={int(mode and profile in ('glint', 'combined', 'interior'))}",
                            "-D", f"HAM_INTERIOR={int(mode and profile == 'interior')}",
                            source, "-Fo", dest], check=True)
            if (dest.read_bytes() == (BASE / dest.name).read_bytes()) != (mode == 0):
                raise RuntimeError("Unexpected difference from Sky baseline")
            asm = subprocess.check_output([dxc, "-dumpbin", dest])
            if b"RayQuery" in asm or b"RaytracingAccelerationStructure" in asm:
                raise RuntimeError("Unexpected DXR requirement")
            ops = sorted(re.findall(rb"call .*?@dx\.op\.(textureStore|textureLoad|textureGather|sampleLevel)\.", asm))
            if b"textureStore" not in ops:
                raise RuntimeError("Missing temporal output")
            signatures.append(ops)
        if signatures[0] != signatures[1]:
            raise RuntimeError("Unexpected change to texture operations")
        for name in files - {dest.name}:
            shutil.copyfile(BASE / name, work / name)
        output.mkdir(exist_ok=True)
        if {p.name for p in output.iterdir()} - files:
            raise RuntimeError("Unexpected files in output folder")
        for p in work.iterdir():
            p.replace(output / p.name)
        print(f"{len(files)} files, one modified kernel, {len(ops)} tracked texture operations")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    versions = parser.add_mutually_exclusive_group()
    versions.add_argument("--v20", action="store_true", help="Build the Interior shader set")
    versions.add_argument("--v11", action="store_true", help="Build the three 1.1 variants only")
    args = parser.parse_args()
    variants = ("fill", "glint", "combined") if args.v11 else ("temporal",)
    for profile in (("interior",) if args.v20 else variants):
        build(profile)
