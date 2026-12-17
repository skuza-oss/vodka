"""Build HAM 0.7 and 0.8 lighting profiles beside the known-good 0.6 shader set."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "target/ham6/ham-no-dxr"
OUT = ROOT / "target/ham7"
KERNELS = ("2dc364df5d3278b8.compute", "940c2635dc1312f4.compute")


def compile_one(dxc, work, name, level, sky=0):
    source = ROOT / "shaders/replace" / (name + ".hlsl")
    dest = work / (name + ".dxil")
    subprocess.run([dxc, "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-WX",
                    "-Qstrip_reflect", "-D", f"HAM_PROBE_MODE={level}",
                    "-D", f"HAM_SKY_MODE={sky}", source, "-Fo", dest], check=True)
    asm = subprocess.check_output([dxc, "-dumpbin", dest])
    if b"RayQuery" in asm or b"RaytracingAccelerationStructure" in asm:
        raise RuntimeError(f"Unexpected DXR requirement in {name}")
    if b"dx.op.textureStore" not in asm:
        raise RuntimeError(f"Missing texture outputs in {name}")
    samples = len(re.findall(rb"call .*?@dx\.op\.sampleLevel\.", asm))
    print(f"{name} mode {level}, sky {sky}: {samples} sampleLevel calls, {dest.stat().st_size} bytes")
    return samples


def build(v08=False):
    output = ROOT / "target/ham8" if v08 else OUT
    profiles = ([(2, "sky", 1), (2, "control", 0), (2, "nosky", 2)] if v08
                else [(1, "balanced", 0), (2, "lean", 0)])
    kits = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    dxc = max(kits.glob("*/x64/dxc.exe"))
    files = [p for p in BASE.iterdir() if p.suffix in {".dxil", ".interface"}]
    for suffix, count in [(".dxil", 108), (".interface", 5)]:
        if sum(p.suffix == suffix for p in files) != count:
            raise RuntimeError(f"Incomplete or unexpected 0.6 set: {suffix}")
    for view in (ROOT / "shaders/replace").glob("*.compute.views"):
        if not (BASE / view.with_suffix(".dxil").name).is_file():
            raise RuntimeError(f"Missing 0.6 kernel for {view.name}")
    output.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        work = Path(tmp)
        counts = {name: compile_one(dxc, work, name, 0) for name in KERNELS}
        for name in KERNELS:
            file = name + ".dxil"
            if (work / file).read_bytes() != (BASE / file).read_bytes():
                raise RuntimeError(f"Default kernel differs from 0.6: {file}")
        for level, profile, sky in profiles:
            staged = work / profile
            staged.mkdir()
            for p in files:
                if p.stem not in KERNELS:
                    shutil.copy2(p, staged)
            for name in KERNELS:
                if compile_one(dxc, staged, name, level, sky) >= counts[name]:
                    raise RuntimeError(f"No sample reduction for {name}")
            # The runtime recognizes this leaf directory for RT root pruning.
            dest = output / profile / "ham-no-dxr"
            dest.mkdir(parents=True, exist_ok=True)
            if {p.name for p in dest.iterdir()} - {p.name for p in files}:
                raise RuntimeError(f"Unexpected files in {dest}")
            for p in staged.iterdir():
                target = dest / p.name
                if not target.exists() or target.read_bytes() != p.read_bytes():
                    p.replace(target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--v08", action="store_true", help="Build only the 0.8 sky variants")
    build(parser.parse_args().v08)
