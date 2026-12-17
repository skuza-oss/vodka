import unittest

from scripts.ham_metrics import summarize


def report(entries):
    return ("the card's time by what ran (LARP_CARD_TIMES), per frame over 60 frames: "
            "graphics queue 10.0 ms in 3 kinds, compute queue 0.0 ms in 0 kinds, "
            "0.0 marks not taken (list full); the heaviest as ms a frame (stretches a "
            f"frame, the longest stretch in ms): {entries}; the draws of all pipelines by their last stage")


class MetricsTests(unittest.TestCase):
    def test_dispatch_marker_and_backlog(self):
        for grid in ("", " 1024x2x3 base=2048"):
            line = ("host GPU device removed after 12 submissions sent ahead of 271 lists; "
                    "a list stopped at command 458 of 473 (op 6 Dispatch); "
                    f"command 458 (op 6 Dispatch): dispatch{grid} [compute 0123456789ABCDEF]")
            result = summarize([line, line])
            self.assertEqual(result["removal_queue"], dict(submissions=12, lists=271))
            command = result["partial_command"]
            self.assertEqual(command["compute_shader"], "0123456789abcdef")
            self.assertEqual(command.get("groups"), [1024, 2, 3] if grid else None)
            self.assertEqual(command.get("base_x"), 2048 if grid else None)

    def test_relay_aggregates_only_reported_windows(self):
        result = summarize(["VODKA-BUILD-ID:HAM-Lite-2.1;", "HAM relay limit=64 lists",
                            "HAM relay limit=64 peak_lists=85 hits=12 wait_us=365",
                            "HAM relay limit=64 peak_lists=60 hits=0 wait_us=100"])
        self.assertEqual(result["engine_build"], "HAM-Lite-2.1")
        self.assertEqual(result["relay"], dict(limit=64, peak_lists=85, hits=12, wait_us=465, windows=2))
        self.assertIsNone(summarize([])["relay"])

    def test_effects_require_first_apply_and_named_fields(self):
        line = ("settings       the title's first settings apply: ours put in: "
                "volumetrics_quality low (the title's high), shadow_particle_shadows off (the title's off), "
                "tree_tessellation_enabled off (the title's on), other low (the title's high), draw_scale 20%")
        self.assertEqual(summarize(["HAM_FX_FOG_QUALITY=low"])["effects_at_start"], {})
        stats = summarize([line])
        self.assertEqual(stats["effects_at_start"], {
            "volumetrics_quality": {"applied": "low", "original": "high"},
            "shadow_particle_shadows": {"applied": "off", "original": "off"},
            "tree_tessellation_enabled": {"applied": "off", "original": "on"}})

    def test_interior_loaded(self):
        for folder in ("ham20/interior", "ham11/combined", "ham11/interior"):
            line = f"shader replaced {folder}/ham-no-dxr/34fb51b8a0312e82.compute.dxil"
            expected = None if folder == "ham11/interior" else folder.split("/")[1]
            self.assertEqual(summarize([line])["indirect_profile_loaded"], expected)

    def test_first_incomplete_gpu_command_is_not_an_unstarted_list(self):
        queued = "host GPU device removed; a list stopped at command 0 of 14 (op 46 BeginCommandList)"
        self.assertIsNone(summarize([queued])["partial_command"])
        for name, expected in [("no marker", False), ("private data", True)]:
            line = (queued + "; a list stopped at command 118 of 189 (op 6 Dispatch)"
                    f"; command 118 (op 6 Dispatch): {name}; reason (0x887A0006)")
            result = summarize([line, line])
            self.assertEqual(result["removal_code"], "0x887A0006")
            self.assertEqual(result["partial_command"], {
                "done": 118, "total": 189, "operation": "Dispatch", "has_marker": expected})
            self.assertNotIn("private data", str(result))


    def test_present_fps_weighted_and_filtered(self):
        def pair(n, us, count):
            return [f"times between presents over {n} frames: shortest 21.0 ms, median 30.0, "
                    f"95th percentile 52.1, 99th 61.0, longest 71.0; total interval {us} us",
                    f"larp_gpu::host: 12.0 fps, 83.3 ms/frame, {count} draws/frame"]
        lines = pair(90, 3000000, 5) + pair(20, 1000000, 3000) + pair(30, 3000000, 4000)
        stats = summarize(lines, min_draws=2000)
        self.assertEqual(stats["paired_present_reports"], 2)
        self.assertEqual(stats["present_fps"], 12.5)
        self.assertEqual(stats["median_of_present_p95_ms"], 52.1)
        self.assertEqual(summarize(lines, tail=1)["present_fps"], 10)
        self.assertIsNone(summarize([lines[0], "gap", lines[-1]])["present_fps"])
        self.assertIsNone(summarize(pair(1, 0, 100))["present_fps"])

        self.assertEqual(stats["fps_by_draw_count"], {"2000-4999": {
            "reports": 2, "seconds": 4.0, "present_fps": 12.5, "reports_at_least_20fps": 1}})
        bins = summarize(pair(1, 1000000, 1999) + pair(5, 1000000, 4999)
                         + pair(10, 1000000, 5000) + pair(20, 1000000, 6999)
                         + pair(30, 1000000, 7000))["fps_by_draw_count"]
        self.assertEqual([bins[k]["present_fps"] for k in ("2000-4999", "5000-6999", "7000+")],
                         [5.0, 15.0, 30.0])
        self.assertEqual(summarize(lines, tail=1)["fps_by_draw_count"]["2000-4999"]["reports"], 1)
        self.assertEqual(summarize([lines[-1]])["fps_by_draw_count"], {})

    def test_hitches_and_submissions_are_independent(self):
        hitch = " WARN host: hitch: frame interval exceeded threshold "
        trace = " INFO thin: deferred lists: submission time on the calling thread "
        stats = summarize([
            "00:01" + hitch + "dt_ms=3000 draws=1",
            "00:02" + hitch + "dt_ms=199.9 draws=2000",
            "00:03" + hitch + "dt_ms=2257.5 thin_wait_ms=2177.3 gpu_wait_ms=0 draws=9541",
            "00:04" + trace + "\x1b[2mtotal_us\x1b[0m=120500 inline_us=90000 sleep_us=30500",
            "00:05" + trace + "total_us=100000",
            "00:06 ERROR host GPU device removed after 11 submissions",
        ], tail=1, min_draws=2000)
        self.assertTrue(stats["device_removed_logged"])
        self.assertEqual(stats["logged_hitches_ge_200ms"], 1)
        self.assertEqual(stats["worst_logged_hitch"]["thin_wait_ms"], 2177.3)
        self.assertEqual(stats["traced_submissions"], 2)
        self.assertEqual(stats["worst_traced_submission"],
                         dict(time="00:04", total_ms=120.5, inline_ms=90, sleep_ms=30.5))
        self.assertIsNone(summarize([])["worst_traced_submission"])

    def test_missing_profile_is_not_zero_cost(self):
        stats = summarize(["larp_gpu::host: 10.0 fps, 100.0 ms/frame"])
        self.assertEqual(stats["median_fps"], 10.0)
        self.assertEqual(stats["gpu_reports"], 0)
        self.assertEqual(stats["gpu_top_ms_when_reported"], [])

    def test_sdr_requires_actual_recording(self):
        lines = ["HAM 0.8 - curva SDR 1"]
        self.assertFalse(summarize(lines)["sdr_correction_recorded"])
        lines.append("HAM SDR scene correction recorded correction=Curve")
        self.assertTrue(summarize(lines)["sdr_correction_recorded"])
        self.assertEqual(summarize(lines)["sdr_correction_mode"], "Curve")
        self.assertIsNone(summarize(["HAM 1.9 - curva SDR 2"])["sdr_correction_mode"])
        self.assertEqual(summarize(["HAM SDR scene correction recorded correction=Clear"])["sdr_correction_mode"], "Clear")

    def test_only_applied_scale_counts(self):
        lines = ["HAM 0.8 - draw 0.40"]
        self.assertIsNone(summarize(lines)["initial_draw_scale_pct"])
        lines.append("settings  the title's first settings apply: ours put in: draw_scale 50%")
        self.assertEqual(summarize(lines)["initial_draw_scale_pct"], 50)

    def test_draw_filter_precedes_tail(self):
        lines = ["larp_gpu::host: 12.0 fps, 83.3 ms/frame, 2000 draws/frame",
                 "larp_gpu::host: 14.0 fps, 71.4 ms/frame, 8100 draws/frame",
                 "larp_gpu::host: 30.0 fps, 33.3 ms/frame, 15 draws/frame",
                 "larp_gpu::host: 29.0 fps, 34.5 ms/frame",
                 "card memory summary card_mb=4120 level=4"]
        self.assertEqual(summarize(lines)["intervals"], 4)
        stats = summarize(lines, min_draws=2000)
        self.assertEqual(stats["intervals"], 2)
        self.assertEqual(stats["median_fps"], 13)
        self.assertEqual(stats["median_draws"], 5050)
        self.assertEqual(stats["memory_samples_mib"], [4120])
        self.assertEqual(summarize(lines, 1, 2000)["median_ms"], 71.4)
        self.assertIsNone(summarize(lines, 1, 8101)["median_fps"])

    def test_intervals_and_gaps(self):
        kernel = "compute 2dc364df5d3278b8 (compute queue)"
        lines = [
            report(f"{kernel} 8.000 (2.0, 4.000)"),
            report(f"between lists 15.000 (2.0, 9.000); {kernel} 1.250 (2.0, 0.750)"),
            report("draws: pixel example 2.000 (1.0, 2.000)"),
        ]
        stats = summarize(lines, 2)
        self.assertEqual(stats["gpu_reports"], 2)
        self.assertEqual(stats["gpu_top_ms_when_reported"],
                         [("draws: pixel example", 2.0, 1), (kernel, 1.25, 1)])


if __name__ == "__main__":
    unittest.main()
