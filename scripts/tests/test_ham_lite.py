import os
from pathlib import Path
import subprocess
import unittest

from scripts.ham_metrics import summarize

ROOT = Path(__file__).resolve().parents[2]


class LiteTests(unittest.TestCase):
    def test_logged_profile(self):
        lines = [r"shader replaced target\ham8\sky\ham-no-dxr\34fb51b8a0312e82.compute.dxil",
                 "FSR: context max_render=640x360 max_upscale=1280x720"]
        self.assertFalse(summarize(lines)["temporal_blue_loaded"])
        self.assertEqual(summarize(lines)["fsr_max_render"], "640x360")
        lines.append(r"shader replaced target\ham10\temporal\ham-no-dxr\34fb51b8a0312e82.compute.dxil")
        self.assertTrue(summarize(lines)["temporal_blue_loaded"])

    @unittest.skipUnless(os.name == "nt", "requires Windows and built HAM profiles")
    def test_shader_delta(self):
        old = ROOT / "target/ham8/sky/ham-no-dxr"
        new = ROOT / "target/ham10/temporal/ham-no-dxr"
        files = {p.name for p in old.iterdir()}
        self.assertEqual(len(files), 113)
        self.assertEqual({p.name for p in new.iterdir()}, files)
        self.assertEqual({name for name in files if (old/name).read_bytes() != (new/name).read_bytes()},
                         {"34fb51b8a0312e82.compute.dxil"})

    @unittest.skipUnless(os.name == "nt", "requires Windows and built HAM profiles")
    def test_lite_modes(self):
        profiles = [
            "lite 1 6 3072 80 temporal 0.50 0 0.30 1 1 2 levels down",
            "reference 1 6 3072 80 sky 0.58 0 0.40 1 1 1 level down",
            "resolution 1 6 3072 80 sky 0.50 0 0.40 1 1 1 level down",
            "distance 1 6 3072 80 sky 0.50 0 0.30 1 1 1 level down",
            "textures 1 6 3072 80 sky 0.50 0 0.30 1 1 2 levels down",
            "diagnostic 1 6 3072 80 temporal 0.50 1 0.30 1 1 2 levels down",
        ]
        for index, expected in enumerate(profiles, 1):
            with self.subTest(index=index):
                result = subprocess.run(["cmd.exe", "/d", "/c", "GTX1650-Lite-v10.bat", "--preview"],
                                        cwd=ROOT, input=str(index).encode(), capture_output=True,
                                        timeout=12, check=True)
                folder = "ham10/temporal" if "temporal" in expected else "ham8/sky"
                selected = ROOT / "target" / folder / "ham-no-dxr"
                self.assertTrue(result.stdout.rstrip().endswith(f"{expected} {selected}".encode()),
                                result.stdout)
