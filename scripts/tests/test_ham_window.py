import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts import ham_cpu, ham_launcher, ham_panel


@unittest.skipUnless(os.name == "nt", "Windows launcher")
class WindowTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="ham test ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "scripts").mkdir()
        for filename in ("ham_panel.py", "ham_profiles.json"):
            shutil.copyfile(ham_launcher.ROOT / "scripts" / filename, self.root / "scripts" / filename)
        self.manifest = self.root / "scripts/ham_profiles.json"
        self.data = json.loads(self.manifest.read_text(encoding="utf8"))

    def test_live_update(self):
        with patch.object(ham_launcher, "ROOT", self.root), patch.object(subprocess, "Popen") as spawn:
            window = ham_launcher.tk.Tk()
            window.withdraw()
            self.addCleanup(window.destroy)
            app = ham_launcher.Launcher(window, check=True)
            self.assertEqual(app.page.selected(), "stable161226")
            app.page.select(4)
            session = object()
            app.child = session
            self.data["version"] = "9.9"
            self.data["profiles"][4]["label"] = "Teste"
            self.manifest.write_text(json.dumps(self.data), encoding="utf8")
            app.reload()
            self.assertEqual(app.page.version, "9.9")
            self.assertEqual(app.page.selected(), "memory")
            self.assertIn("Teste", app.page.buttons[4]["text"])
            self.assertEqual(app.page.start_button["state"], "disabled")
            self.assertIs(app.child, session)
            active = app.page
            self.manifest.write_text("{", encoding="utf8")
            with self.assertRaises(ValueError):
                app.reload()
            self.assertIs(app.page, active)
            spawn.assert_not_called()

    def test_previous_version_keeps_selection_on_update(self):
        with patch.object(ham_launcher, "ROOT", self.root), patch.object(subprocess, "Popen") as spawn:
            previous = dict(self.data, version="1.4", profiles=self.data["profiles"][:11])
            self.manifest.write_text(json.dumps(previous), encoding="utf8")
            window = ham_launcher.tk.Tk()
            window.withdraw()
            self.addCleanup(window.destroy)
            app = ham_launcher.Launcher(window, check=True)
            app.page.select(10)
            self.manifest.write_text(json.dumps(self.data), encoding="utf8")
            app.reload()
            self.assertEqual(app.page.selected(), "dred")
            app.page.buttons[11].invoke()
            self.assertEqual(app.page.selected(), "aim20")
            spawn.assert_not_called()

    def test_update_from_16_keeps_previous_mode_and_exposes_17(self):
        with patch.object(ham_launcher, "ROOT", self.root), patch.object(subprocess, "Popen") as spawn:
            previous = dict(self.data, version="1.6", profiles=self.data["profiles"][:18])
            self.manifest.write_text(json.dumps(previous), encoding="utf8")
            window = ham_launcher.tk.Tk()
            window.withdraw()
            self.addCleanup(window.destroy)
            app = ham_launcher.Launcher(window, check=True)
            app.page.select(17)
            self.manifest.write_text(json.dumps(self.data), encoding="utf8")
            app.reload()
            self.assertEqual(app.page.selected(), "light20")
            app.page.buttons[18].invoke()
            self.assertEqual(app.page.selected(), "city17")
            app.page.buttons[19].invoke()
            self.assertEqual(app.page.selected(), "trace17")
            app.page.buttons[20].invoke()
            self.assertEqual(app.page.selected(), "city18")
            app.page.buttons[21].invoke()
            self.assertEqual(app.page.selected(), "trace18")
            app.page.buttons[22].invoke()
            self.assertEqual(app.page.selected(), "clear19")
            app.reload()
            self.assertEqual(app.page.selected(), "clear19")
            app.page.buttons[26].invoke()
            self.assertEqual(app.page.selected(), "interior20")
            spawn.assert_not_called()

    def test_report_in_panel(self):
        log = self.root / "example.log"
        log.write_text("times between presents over 75 frames: shortest 30.1 ms, median 60.0, "
                       "95th percentile 82.1, 99th 110.0, longest 130.0; total interval 5000000 us\n"
                       "larp_gpu::host: 12.0 fps, 83.3 ms/frame, 4500 draws/frame\n"
                       "hitch: frame interval exceeded threshold dt_ms=259 draws=3000\n"
                       "host GPU device removed after 12 submissions (0x887A0006)\n", encoding="utf8")
        self.assertIn("código 3", ham_panel.session_status(log, 3))
        ham_cpu.session_report(log)
        status = ham_panel.session_status(log, 3)
        self.assertIn("Falha da GPU", status)
        self.assertIn("0x887A0006", status)
        self.assertIn("1 pausa de 200 ms ou mais", status)
        self.assertIn("15,0 FPS", status)
        summary = log.with_suffix(".summary.json")
        self.assertNotIn(str(self.root), summary.read_text())
        summary.write_text("{", encoding="utf8")
        self.assertIn("código 3", ham_panel.session_status(log, 3))

    def test_22_update_preserves_stable_and_isolates_control(self):
        previous = dict(self.data, version="2.1", profiles=self.data["profiles"][:39])
        self.manifest.write_text(json.dumps(previous), encoding="utf8")
        with patch.object(ham_launcher, "ROOT", self.root), patch.object(subprocess, "Popen") as spawn:
            window = ham_launcher.tk.Tk()
            window.withdraw()
            self.addCleanup(window.destroy)
            app = ham_launcher.Launcher(window, check=True)
            stable = app.page.profiles[0]
            self.manifest.write_text(json.dumps(self.data), encoding="utf8")
            app.reload()
            self.assertEqual(app.page.selected(), "stable161226")
            self.assertEqual(stable, app.page.profiles[0])
            app.page.buttons[39].invoke()
            self.assertEqual(app.page.selected(), "balance22")
            spawn.assert_not_called()
            with patch.dict(os.environ, HAM_FX_FOG_LIGHTING="low", HAM_TREE_TESSELLATION="0"), \
                    patch.object(ham_panel, "validate", return_value=self.root / "fake.exe"):
                ham_panel.launch(self.root, "2.2", app.page.profiles[41])
                env = spawn.call_args.kwargs["env"]
                self.assertNotIn("HAM_FX_FOG_LIGHTING", env)
                self.assertNotIn("HAM_TREE_TESSELLATION", env)

    def test_refuse_bad_queue_limit(self):
        self.data["profiles"][30]["settings"]["LARP_LATE_MOST"] = "0"
        self.manifest.write_text(json.dumps(self.data), encoding="utf8")
        with self.assertRaises(ValueError):
            ham_panel.config(self.root)

    def test_safe_settings(self):
        self.data["settings"]["LARP_DROP_UNBUILT_RT"] = "0"
        self.manifest.write_text(json.dumps(self.data), encoding="utf8")
        with self.assertRaises(ValueError):
            ham_panel.config(self.root)

    def test_engine_allowlist(self):
        self.data["profiles"][0]["engine"] = "../other"
        self.manifest.write_text(json.dumps(self.data), encoding="utf8")
        with self.assertRaises(ValueError):
            ham_panel.config(self.root)

    def test_profiles_and_log(self):
        version, profiles = ham_panel.config(self.root)
        self.assertEqual(version, "2.2")
        game = self.root / "example & !.exe"
        with patch.object(ham_panel, "validate", return_value=game), patch.object(subprocess, "Popen") as spawn, \
                patch.dict(os.environ, HAM_STRICT_LISTS="1", LARP_LATE_MOST="999", HAM_DISPATCH_MARKERS="0"):
            self.assertEqual(profiles[38]["id"], "combined")
            self.assertEqual(profiles[0]["id"], "stable161226")
            self.assertIn("16/12/2026", profiles[0]["label"])
            for field in ("engine", "settings", "folder"):
                self.assertEqual(profiles[0][field], profiles[37][field])
            for position, profile in enumerate(profiles):
                # Use the original profile numbers for the historical assertions.
                i = {0: 37, 38: 0}.get(position, position)
                _, log = ham_panel.launch(self.root, version, profile)
                env = spawn.call_args.kwargs["env"]
                self.assertEqual(env["GAME"], str(game))
                self.assertEqual(env["HAM_SESSION_REPORT"], "1")
                self.assertNotIn(str(game), log.read_text())
                self.assertEqual(env["LARP_CARD_TIMES"], "1" if i in (5, 24) else "0")
                self.assertEqual(env["LARP_LITE_PLACEMENT_PERCENT"], "75" if i == 4 or 26 <= i < 30 or i == 35 else "80")
                self.assertEqual(env["LARP_DROP_UNBUILT_RT"], "1")
                engine = ("ham8" if i < 11 else "ham15" if i < 18 else
                          "ham17" if i < 20 else "ham18" if i < 22 else "ham19" if i < 30 else "ham21" if i < 39 else "ham22")
                self.assertEqual(env["HAM_ENGINE"], engine)
                self.assertEqual(Path(env["LARP_FSR_PATH"]), self.root / "target" / engine / "fsr")
                self.assertEqual(env["LARP_DRAW_SCALE"], "0.20" if i == 12 or i >= 16 else "0.30")
                scale = {6: "0.58", 7: "0.6666667", 23: "0.58", 28: "0.58", 40: "0.54"}.get(i, "0.50")
                self.assertEqual(env["LARP_UPSCALER_SCALE"], scale)
                self.assertEqual(env["LARP_SHARPENING"], "0.2" if i >= 39 else "0.1" if i in (6, 7, 11, 12) or i >= 14 else "0")
                if i in (16, 17):
                    self.assertEqual(profile["settings"], profiles[12]["settings"] | {
                        "LARP_ARENA_KEEP": "64", "LARP_INFLATE_CACHE_MB": "96",
                        "LARP_D3D12_DRED": "1" if i == 16 else "hw"})
                self.assertTrue(log.name.startswith("ham-22-"))
                if i < 30:
                    self.assertNotIn("LARP_LATE_MOST", env)
                    self.assertNotIn("HAM_DISPATCH_MARKERS", env)
                if i >= 39:
                    changes = {"LARP_SHARPENING": "0.2"}
                    if i in (39, 40):
                        changes.update(HAM_TREE_TESSELLATION="0", HAM_FX_FOG_QUALITY="low",
                                       HAM_FX_GRASS_SHADOWS="low", HAM_FX_PARTICLE_SHADOWS="off",
                                       HAM_FX_FOG_LIGHTING="low", HAM_FX_FOG_UNCLAMPED="off")
                    if i == 40:
                        changes["LARP_UPSCALER_SCALE"] = "0.54"
                    self.assertEqual(profile["settings"], profiles[0]["settings"] | changes)
                    self.assertEqual(profile["folder"], profiles[0]["folder"])
                    for key, value in changes.items():
                        self.assertEqual(env[key], value)
                    self.assertEqual(env["LARP_LATE_MOST"], "64")
                    self.assertEqual(env["LARP_GPU_DETILE"], "0")
                    self.assertEqual(env["LARP_ASYNC_COMPUTE"], "0")
                elif i >= 36:
                    key, value = ("LARP_GPU_DETILE", "1") if i == 36 else ("LARP_ASYNC_COMPUTE", "0")
                    self.assertEqual(profile["settings"], profiles[30]["settings"] | {key: value})
                    self.assertEqual(profile["folder"], profiles[30]["folder"])
                elif i >= 30:
                    limit = ("64", "32", "96", "128", "256", "64")[i-30]
                    base = profiles[17 if i < 35 else 27]
                    self.assertEqual(profile["settings"], base["settings"] | {
                        "LARP_LATE_MOST": limit, "HAM_DISPATCH_MARKERS": "1",
                        "LARP_GPU_DETILE": "1" if i == 35 else "0"})
                    self.assertEqual(profile["folder"], base["folder"])
                    self.assertEqual(env["LARP_LATE_MOST"], limit)
                    self.assertEqual(env["HAM_DISPATCH_MARKERS"], "1")
                    self.assertIn("late_most " + limit + " -", log.read_text())
                elif i >= 26:
                    self.assertEqual(profile["settings"], profiles[22]["settings"] | {
                        "HAM_STRICT_LISTS": "1", "LARP_D3D12_DRED": "1" if i == 26 else "hw",
                        "LARP_LITE_PLACEMENT_PERCENT": "75", "LARP_ARENA_KEEP": "32",
                        "LARP_INFLATE_CACHE_MB": "64", "LARP_UPSCALER_SCALE": scale})
                    self.assertEqual(profile["shader"], "ham11/combined" if i == 29 else "ham20/interior")
                elif i >= 22:
                    common = profiles[20]["settings"] | {
                        "HAM_SDR_CURVE": "2", "HAM_STRICT_LISTS": "0", "LARP_ASYNC_COMPUTE": "0",
                        "LARP_SUBMIT_AHEAD": "0", "HAM_TREE_TESSELLATION": "0", "LARP_HITCH_MS": "200"}
                    diff = {23: {"LARP_UPSCALER_SCALE": "0.58"},
                            24: {"LARP_D3D12_DRED": "1", "LARP_CARD_TIMES": "1"},
                            25: {"HAM_SDR_CURVE": "1"}}.get(i, {})
                    self.assertEqual(profile["settings"], common | diff)
                    self.assertIn("async_compute 0 - submit_ahead " + env["LARP_SUBMIT_AHEAD"], log.read_text())
                elif i >= 18:
                    self.assertEqual(profile["settings"], profiles[17 if i % 2 == 0 else 16]["settings"] |
                                     {"HAM_STRICT_LISTS": "1"})
                    self.assertIn("strict 1", log.read_text())
                else:
                    self.assertNotIn("HAM_STRICT_LISTS", env)
                if i == 15:
                    self.assertEqual(profile["settings"], profiles[14]["settings"] | {
                        "LARP_ARENA_KEEP": "64", "LARP_INFLATE_CACHE_MB": "96",
                        "LARP_SEND_AS_PREPARED": "0", "LARP_COALESCE_SENDS": "0"})
                if 11 <= i < 26 or i == 29:
                    self.assertEqual(profile["folder"], profiles[38]["folder"])
                    self.assertIn("engine " + engine, log.read_text())
                if i in (11, 12):
                    self.assertEqual(env["LARP_FRAME_RATE"], "20")
                    self.assertEqual(env["LARP_MIP_BIAS"], "0")
                    self.assertEqual(env["LARP_TRAFFIC_DENSITY"], "0.65" if i == 11 else "0.40")
                    self.assertEqual(env["LARP_CROWD_DENSITY"], "0.50" if i == 11 else "0.25")
                if i == 13:
                    self.assertEqual(profile["settings"], profiles[38]["settings"])
                if i == 14:
                    self.assertEqual(profile["settings"], profiles[11]["settings"] | {"LARP_D3D12_DRED": "hw"})
                if i in (6, 7):
                    self.assertEqual(profile["folder"], profiles[38]["folder"])
                    self.assertEqual(profile["settings"], profiles[38]["settings"] | {
                        "LARP_UPSCALER_SCALE": scale, "LARP_SHARPENING": "0.1"})
                    self.assertIn("nitidez 0.1", log.read_text())
                if i in (8, 9):
                    self.assertEqual(profile["folder"], profiles[38]["folder"])
                    change = {"LARP_THIN_TRACE_MS": "100"} if i == 8 else {"LARP_MIP_BIAS": "0"}
                    self.assertEqual(profile["settings"], profiles[38]["settings"] | change)
                    self.assertIn("trace_ms 100" if i == 8 else "mip 0 -", log.read_text())
                self.assertEqual(env["LARP_SHADER_REPLACE"], str(profile["folder"]))
                self.assertNotIn("LARP_PIPELINE_WORKERS", env)
                if i == 10:
                    self.assertEqual(profile["id"], "dred")
                    self.assertEqual(profile["folder"], profiles[38]["folder"])
                    self.assertEqual(profile["settings"], profiles[38]["settings"] | {"LARP_D3D12_DRED": "hw"})
                    self.assertEqual(env["LARP_D3D12_DRED"], "hw")
            self.assertEqual(spawn.call_count, 42)

    def test_executable_check(self):
        exe = ham_launcher.ROOT / "HAM-VODKA-Lite.exe"
        subprocess.run([exe, "--check"], cwd=self.root, check=True, timeout=20)
