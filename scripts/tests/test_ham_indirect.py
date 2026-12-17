import os
from pathlib import Path
import subprocess
import unittest

from scripts.ham_metrics import summarize
from scripts.tests.test_ham_metrics import report

ROOT = Path(__file__).resolve().parents[2]


class IndirectTests(unittest.TestCase):
    def test_timing_and_memory(self):
        a = "draws: mesh 89a622617919c92a + pixel 6539386abadf88c7 3.1 (2.0, 1.0)"
        b = "draws: mesh adc5c689b0552cc2 + pixel 64ea0f3428db6a24 2.3 (2.0, 1.0)"
        lines = [report(a + "; " + b), report(a).replace("queue 10.0", "queue 20.0"),
                 "card memory summary pools=Copies 673, Bind 84 card_mb=4233",
                 r"shader replaced target\ham11\fill\ham-no-dxr\34fb51b8a0312e82.compute.dxil"]
        stats = summarize(lines)
        self.assertEqual(stats["indirect_profile_loaded"], "fill")
        self.assertEqual(stats["copies_samples_mib"], [673])
        self.assertEqual(stats["graphics_queue_median_ms"], 15.0)
        self.assertEqual(stats["foliage_pair_median_ms"], 5.4)
        self.assertEqual(stats["foliage_pair_reports"], 1)
        self.assertIsNone(summarize(lines, 1)["foliage_pair_median_ms"])
        self.assertEqual(summarize(lines, 1)["graphics_queue_median_ms"], 20.0)

    @unittest.skipUnless(os.name == "nt", "requires built Windows profiles")
    def test_variants(self):
        base = ROOT / "target/ham8/sky/ham-no-dxr"
        files = {p.name for p in base.iterdir()}
        self.assertEqual(len(files), 113)
        kernel = "34fb51b8a0312e82.compute.dxil"
        variants = set()
        for name in ("combined", "glint", "fill"):
            folder = ROOT / "target/ham11" / name / "ham-no-dxr"
            self.assertEqual(files, {p.name for p in folder.iterdir()})
            self.assertEqual({f for f in files if (base/f).read_bytes() != (folder/f).read_bytes()}, {kernel})
            variants.add((folder/kernel).read_bytes())
        self.assertEqual(len(variants), 3)

    @unittest.skipUnless(os.name == "nt", "requires built Windows profiles")
    def test_modes(self):
        for key, (mode, profile, pct, times) in enumerate([
                ("combined", "combined", 80, 0), ("fill", "fill", 80, 0),
                ("glint", "glint", 80, 0), ("reference", "sky", 80, 0),
                ("memory", "combined", 75, 0), ("diagnostic", "combined", 80, 1)], 1):
            with self.subTest(key=key):
                result = subprocess.run(["cmd.exe", "/d", "/c", "GTX1650-Lite-v11.bat", "--preview"],
                                        cwd=ROOT, input=str(key).encode(), capture_output=True,
                                        timeout=12, check=True)
                folder = ROOT / "target" / ("ham8" if profile == "sky" else "ham11") / profile / "ham-no-dxr"
                expected = f"{mode} 1 6 3072 {pct} {profile} 0.50 {times} 0.30 1 1 2 levels down {folder}"
                self.assertTrue(result.stdout.rstrip().endswith(expected.encode()), result.stdout)
