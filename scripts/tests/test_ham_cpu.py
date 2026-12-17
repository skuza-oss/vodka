import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts import ham_cpu


class CpuTests(unittest.TestCase):
    def test_report_only_counts_ram_during_selected_intervals(self):
        import json
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "sample.log"
            with log.open("w", encoding="utf8") as f:
                for sec, draws in ((5, 10), (10, 2500), (20, 3500)):
                    f.write("times between presents over 100 frames: 95th percentile 55.0, total interval 5000000 us\n")
                    f.write(f"2026-12-16T03:00:{sec:02d}Z INFO larp_gpu::host: 20.0 fps, 50.0 ms/frame, {draws} draws/frame\n")
            log.with_suffix(".cpu.csv").write_text("utc,available_mib\n" + "".join(
                f"2026-12-16T03:00:{sec:02d}+00:00,{free}\n"
                for sec, free in ((3, 2), (7, 1000), (11, 4), (16, 2048), (21, 1))))
            ham_cpu.session_report(log)
            data = json.loads(log.with_suffix(".summary.json").read_text())
            self.assertEqual(data["reports_at_least_20fps"], 2)
            self.assertEqual(data["present_seconds"], 10)
            self.assertEqual(data["ram_samples"], 2)
            self.assertEqual(data["samples_below_2gib"], 1)
            self.assertEqual(data["min_available_mib"], 1000)
            self.assertEqual(data["median_available_mib"], 1524)


    def test_busy_excludes_idle(self):
        a = ham_cpu.ProcessorTimes(10, 20, 5)
        b = ham_cpu.ProcessorTimes(30, 50, 15)
        self.assertEqual(ham_cpu.busy_pct(a, b), 50.0)
        self.assertIsNone(ham_cpu.busy_pct(b, a))
        self.assertIsNone(ham_cpu.busy_pct(a, a))
        self.assertIsNone(ham_cpu.busy_pct(None, b))

    def test_run_with_mock_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            game = Path(tmp) / "test & file!.exe"
            game.touch()
            log = Path(tmp) / "cpu6.log"
            log.write_bytes(b"header\n")
            env = {"GAME": str(game), "LOG": str(log), "HAM_CARD_MB": "2816"}
            with patch.dict(os.environ, env), patch.object(subprocess, "Popen") as spawn, \
                    patch.object(ham_cpu, "monitor", return_value=19) as monitor:
                self.assertEqual(ham_cpu.run(), 19)
                cmd = spawn.call_args.args[0]
                self.assertEqual(cmd[-1], game.resolve())
                self.assertEqual(cmd[cmd.index("--card-budget") + 1], "2816")
                self.assertEqual(cmd[cmd.index("--stream-budget") + 1], "2048")
                self.assertEqual(monitor.call_args.args[1], log.with_suffix(".cpu.csv"))
                self.assertEqual(log.read_bytes(), b"header\n")
                self.assertEqual(cmd[0], ham_cpu.ROOT / "target/ham8/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham15"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham15/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham17"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham17/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham18"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham18/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham19"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham19/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham21"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham21/vodka.exe")
                os.environ["HAM_ENGINE"] = "ham22"
                self.assertEqual(ham_cpu.run(), 19)
                self.assertEqual(spawn.call_args.args[0][0], ham_cpu.ROOT / "target/ham22/vodka.exe")
                os.environ["HAM_ENGINE"] = "../other"
                spawn.reset_mock()
                self.assertEqual(ham_cpu.run(), 1)
                spawn.assert_not_called()
            game.unlink()
            game.mkdir()
            with patch.dict(os.environ, env), patch.object(subprocess, "Popen") as spawn:
                self.assertEqual(ham_cpu.run(), 1)
                spawn.assert_not_called()

    @unittest.skipUnless(os.name == "nt", "requires cmd and installed HAM 0.8")
    def test_preview_profiles(self):
        expected = ["cpu6 0 6 3072 80", "reference 1 6 3072 80", "gpu8 1 8 3072 80",
                    "cpu8 0 8 3072 80", "budget 1 6 2816 80", "ram70 1 6 2816 70"]
        for key, mode in enumerate(expected, 1):
            with self.subTest(mode=mode):
                result = subprocess.run(["cmd.exe", "/d", "/c", "GTX1650-Lite-v09.bat", "--preview"],
                                        cwd=ham_cpu.ROOT, input=str(key).encode(),
                                        capture_output=True, timeout=12)
                self.assertEqual(result.returncode, 0, result.stdout)
                self.assertIn((mode + " sky 0.58 0 0.40 1 1 ").encode(), result.stdout)
                self.assertIn(rb"target\ham8\sky\ham-no-dxr", result.stdout)
