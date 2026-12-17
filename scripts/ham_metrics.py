"""Summarize VODKA log intervals without loading a title or any GPU runtime."""

import argparse
from collections import defaultdict
import re
from pathlib import Path
from statistics import median


def by_draw_count(samples, presentation):
    """Compare paired windows at similar draw counts. Draw count is not scene identity."""
    buckets = defaultdict(list)
    for (_, _, draws), timing in zip(samples, presentation, strict=True):
        if timing is None or draws is None or draws < 2000:
            continue
        key = "2000-4999" if draws < 5000 else "5000-6999" if draws < 7000 else "7000+"
        buckets[key].append(timing)
    result = {}
    for key, pairs in buckets.items():
        frames = sum(n for n, _, _ in pairs)
        elapsed = sum(us for _, us, _ in pairs)
        result[key] = {
            "reports": len(pairs),
            "seconds": round(elapsed / 1e6, 3),
            "present_fps": round(frames * 1e6 / elapsed, 2),
            "reports_at_least_20fps": sum(n * 1_000_000 >= 20 * us for n, us, _ in pairs),
        }
    return result


def summarize(lines, tail=0, min_draws=0, *, on_interval=None):
    samples = []
    presentation = []
    pending = None
    memory = []
    levels = []
    shaders = set()
    miss_kernels = set()
    retries = set()
    refused = set()
    dropped_rt = set()
    workers = None
    draw_scale = None
    fsr_max_render = None
    temporal_blue_loaded = False
    indirect_profile = None
    copies = []
    queues = []
    sdr_recorded = False
    sdr_mode = None
    effects = {}
    reports = []
    slow_frames = []
    submissions = []
    device_removed = False
    removal_code = None
    partial_command = None
    relay = None
    removal_queue = None
    build = None
    for line in lines:
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        if "VODKA-BUILD-ID:" in line and (match := re.search(r"VODKA-BUILD-ID:(HAM-Lite-[0-9.]+);", line)):
            build = match[1]
        if "HAM relay limit=" in line:
            sample = re.search(r"HAM relay limit=(\d+) peak_lists=(\d+) hits=(\d+) wait_us=(\d+)", line)
            if sample:
                limit, peak, count, elapsed = map(int, sample.groups())
                if relay is None:
                    relay = dict(limit=limit, peak_lists=0, hits=0, wait_us=0, windows=0)
                relay["peak_lists"] = max(peak, relay["peak_lists"])
                relay["hits"] += count
                relay["wait_us"] += elapsed
                relay["windows"] += 1
        if "host GPU device removed" in line:
            backlog = re.search(r"removed after (\d+) submissions sent ahead of (\d+) lists", line)
            if backlog:
                removal_queue = dict(submissions=int(backlog[1]), lists=int(backlog[2]))
            device_removed = True
            if not removal_code and (reason := re.search(r"\((0x[89a-fA-F][0-9A-Fa-f]{7})\)", line)):
                removal_code = reason[1]
            if partial_command is None:
                # A queued list at command zero says nothing about where progress stopped.
                for entry in re.finditer(r"stopped at command (\d+) of (\d+) \(op \d+ (\w+)\)", line):
                    done, total = int(entry[1]), int(entry[2])
                    if not 0 < done < total:
                        continue
                    details = line[entry.end():].partition("a list stopped at command")[0]
                    marker = re.search(rf"; command {done} \(op \d+ {entry[3]}\): ([^;\r\n]+)", details)
                    partial_command = {"done": done, "total": total, "operation": entry[3],
                                       "has_marker": marker[1].strip() != "no marker" if marker else None}
                    if marker and entry[3] == "Dispatch":
                        dispatch = re.search(
                            r"\bdispatch(?: (\d+)x(\d+)x(\d+) base=(\d+))? \[compute ([0-9a-fA-F]{16})\]",
                            marker[1])
                        if dispatch:
                            partial_command["compute_shader"] = dispatch[5].lower()
                            if dispatch[1]:
                                partial_command["groups"] = list(map(int, dispatch.groups()[:3]))
                                partial_command["base_x"] = int(dispatch[4])
                    break
        if "hitch: frame interval exceeded threshold" in line:
            fields = {k: float(v) for k, v in re.findall(r"\b(\w+)=(\d+(?:\.\d+)?)", line)}
            if fields.get("dt_ms", 0) >= 200 and fields.get("draws", 0) >= min_draws:
                keys = ("dt_ms", "thin_wait_ms", "gpu_wait_ms", "pso_wait_ms", "draws")
                slow_frames.append({"time": line.split()[0], **{k: fields.get(k) for k in keys}})
        if "deferred lists: submission time on the calling thread" in line:
            parts = {k + "_ms": int(v) / 1000 for k, v in
                     re.findall(r"\b(total|closed|inline|sleep|other)_us=(\d+)\b", line)}
            if "total_ms" in parts:
                submissions.append({"time": line.split()[0], **parts})
        if "the card's time by what ran (LARP_CARD_TIMES)" in line:
            # The runtime reports only the top 40. Missing entries are not zero.
            entries = line.partition("the longest stretch in ms): ")[2].partition("; the draws of all")[0]
            report = {}
            for entry in entries.split("; "):
                match = re.fullmatch(r"(.+) ([0-9.]+) \([0-9.]+, [0-9.]+\)", entry.strip())
                if match and not match[1].startswith("between lists"):
                    report[match[1]] = float(match[2])
            if report:
                reports.append(report)
                queue = re.search(r"graphics queue ([0-9.]+) ms", line)
                queues.append(float(queue[1]) if queue else None)
        if "HAM SDR scene correction recorded" in line:
            sdr_recorded = True
            mode = re.search(r"\bcorrection=(Clear|Curve|Lift)\b", line)
            if mode:
                sdr_mode = mode[1]
        if "FSR:" in line:
            size = re.search(r"\bmax_render=(\d+x\d+)", line)
            if size:
                fsr_max_render = size[1]
        if "first settings apply" in line:
            # Record the values actually written, not just the launcher's requests.
            for key, applied, original in re.findall(
                r"\b(tree_tessellation_enabled|shadow_grass_shadows|shadow_particle_shadows|"
                r"volumetrics_quality|volumetrics_lighting_quality|volumetrics_raymarch_resolution_unclamped) "
                r"(on|off|low|medium|high|ultra) \(the title's ([a-z0-9.+-]{1,12})\)", line
            ):
                effects.setdefault(key, {"applied": applied, "original": original})
            scale = re.search(r"\bdraw_scale (\d+)%", line)
            if scale:
                draw_scale = int(scale[1])
        # Meter::intervals_line emits a separate line immediately before the
        # frame summary. Never carry it across an unrelated or missing line.
        before, pending = pending, None
        if "times between presents over" in line:
            timing = re.search(r"times between presents over (\d+) frames: .*?95th percentile "
                               r"(\d+(?:\.\d+)?), .*?total interval (\d+) us", line)
            if timing and int(timing[3]) > 0 and int(timing[1]) > 0:
                pending = (int(timing[1]), int(timing[3]), float(timing[2]))
        frame = re.search(r"larp_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame", line)
        if frame:
            draws = re.search(r"\b(\d+) draws/frame\b", line)
            count = int(draws[1]) if draws else None
            if not min_draws or (count is not None and count >= min_draws):
                samples.append((float(frame[1]), float(frame[2]), count))
                presentation.append(before)
                if before and on_interval:
                    on_interval(line.split()[0], before[1])
        if "card memory summary" in line:
            pool = re.search(r"\bCopies (\d+)\b", line)
            if pool:
                copies.append(int(pool[1]))
            fields = dict(re.findall(r"(\w+)=(\d+)", line))
            if "card_mb" in fields:
                memory.append(int(fields["card_mb"]))
        if "streaming pressure:" in line or "card memory summary" in line:
            level = re.search(r"\blevel=(\d+)", line)
            if level:
                levels.append(int(level[1]))
        if "shader replaced" in line:
            variant = re.search(r"(?:ham11/(fill|glint|combined)|ham20/(interior))/ham-no-dxr/34fb51b8a0312e82\.compute\.dxil",
                                line.replace("\\", "/"))
            if variant:
                indirect_profile = variant[1] or variant[2]
            if "ham10/temporal/ham-no-dxr/34fb51b8a0312e82.compute.dxil" in line.replace("\\", "/"):
                temporal_blue_loaded = True
            shaders.update(re.findall(r"2dc364df5d3278b8|940c2635dc1312f4", line))
            if "ham-no-dxr" in line:
                miss_kernels.update(re.findall(r"([0-9a-f]{16})\.compute\.dxil", line))
        if "host pipeline: refused" in line:
            hashes = re.findall(r"compute ([0-9a-f]{16})", line)
            if "retrying" in line:
                retries.update(hashes)
            elif "refused error=" in line:
                refused.update(hashes)
        if "a dispatch over structures nothing has built is dropped" in line:
            dropped_rt.update(re.findall(r'hash="([0-9a-f]{16})"', line))
        count = re.search(r"recording threads: (\d+)", line)
        if count:
            workers = int(count[1])
    if tail > 0:
        samples = samples[-tail:]
        presentation = presentation[-tail:]
        reports = reports[-tail:]
        queues = queues[-tail:]
    queue_times = [ms for ms in queues if ms is not None]
    foliage = []
    for report in reports:
        # Count only simultaneous observations, never replace a missing top-40 entry with zero.
        pair = ("draws: mesh 89a622617919c92a + pixel 6539386abadf88c7",
                "draws: mesh adc5c689b0552cc2 + pixel 64ea0f3428db6a24")
        if all(name in report for name in pair):
            foliage.append(sum(report[name] for name in pair))
    costs = defaultdict(list)
    for report in reports:
        for name, ms in report.items():
            costs[name].append(ms)
    ranked = sorted(costs, key=lambda name: median(costs[name]), reverse=True)
    draw_counts = [n for _, _, n in samples if n is not None]
    paired = [item for item in presentation if item is not None]
    elapsed = sum(us for _, us, _ in paired)
    frames = sum(n for n, _, _ in paired)
    return {
        "paired_present_reports": len(paired),
        "fps_by_draw_count": by_draw_count(samples, presentation),
        "present_seconds": round(elapsed / 1e6, 3),
        "reports_at_least_20fps": sum(n * 1_000_000 >= 20 * us for n, us, _ in paired),
        "present_fps": round(frames * 1e6 / elapsed, 2) if elapsed else None,
        "median_of_present_p95_ms": median(p95 for _, _, p95 in paired) if paired else None,
        "device_removed_logged": device_removed,
        "removal_code": removal_code,
        "partial_command": partial_command,
        "engine_build": build,
        "relay": relay,
        "removal_queue": removal_queue,
        "logged_hitches_ge_200ms": len(slow_frames),
        "worst_logged_hitch": max(slow_frames, key=lambda x: x["dt_ms"], default=None),
        "traced_submissions": len(submissions),
        "worst_traced_submission": max(submissions, key=lambda x: x["total_ms"], default=None),
        "indirect_profile_loaded": indirect_profile,
        "copies_samples_mib": copies,
        "graphics_queue_median_ms": median(queue_times) if queue_times else None,
        "foliage_pair_median_ms": round(median(foliage), 3) if foliage else None,
        "foliage_pair_reports": len(foliage),
        "fsr_max_render": fsr_max_render,
        "effects_at_start": effects,
        "temporal_blue_loaded": temporal_blue_loaded,
        "sdr_correction_recorded": sdr_recorded,
        "sdr_correction_mode": sdr_mode,
        "initial_draw_scale_pct": draw_scale,
        "median_draws": median(draw_counts) if draw_counts else None,
        "intervals": len(samples),
        "median_fps": median(x for x, _, _ in samples) if samples else None,
        "median_ms": median(y for _, y, _ in samples) if samples else None,
        "memory_samples_mib": memory,
        "max_pressure_seen": max(levels, default=None),
        "recording_threads": workers,
        "gi_shaders_loaded": sorted(shaders),
        "compute_loaded_from_no_dxr_folder": len(miss_kernels),
        "compute_retries": len(retries),
        "compute_refused": sorted(refused),
        "rt_drops": sorted(dropped_rt),
        "gpu_reports": len(reports),
        "gpu_top_ms_when_reported": [
            (name, round(median(costs[name]), 3), len(costs[name]))
            for i, name in enumerate(ranked)
            if i < 5 or any(k in name for k in ("2dc364df5d3278b8", "940c2635dc1312f4", "34fb51b8a0312e82"))
        ],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path)
    parser.add_argument("--tail", type=int, default=0, help="Limit frame samples and GPU reports to the last N of each")
    parser.add_argument("--min-draws", type=int, default=0,
                        help="Filter frame samples and hitches by draws. Hitches ignore --tail. "
                             "Submission traces and memory cover the entire log.")
    args = parser.parse_args()
    if args.min_draws < 0:
        parser.error("--min-draws must be nonnegative")
    for path in args.logs:
        with path.open(encoding="utf-8-sig", errors="replace") as log:
            print(path, summarize(log, args.tail, args.min_draws))
