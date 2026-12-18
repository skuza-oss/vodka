use super::super::Panel;
use larp_core::i18n::{display_width, text};

pub(super) fn translate(panel: &mut Panel) {
    for row in &mut panel.rows {
        let mut end = panel.columns as usize;
        for span in row.spans.iter_mut().rev() {
            let at = span.column as usize;
            let right = at + display_width(&span.text) == panel.columns as usize;
            let key = match span.text.as_str() {
                "0.1% low" => "perf.01pct_low",
                "1% low" => "perf.1pct_low",
                "Budget left" => "perf.budget_left",
                "compiling" | "in progress" => "perf.compiling",
                "heaps' free space" => "perf.heaps_free",
                "longest" => "perf.longest",
                "pipelines" => "perf.pipelines",
                "shared" => "perf.shared",
                "the smaller ones" => "perf.smaller_pools",
                "named by no pool" => "perf.unnamed_vram",
                "VRAM target" => "perf.vram_target",
                "alias pool, shared" => "pool.alias_pool",
                "bind scratch, tables" => "pool.bind",
                "title memory copies" => "pool.copies",
                "diagnostics" => "pool.diagnostics",
                "fed graphics heap" => "pool.fed_heap",
                "frame generation" => "pool.frame_gen",
                "geometry pieces" => "pool.geometry",
                "ray reconstruction" => "pool.ray_reconstruction",
                "ray tracing" => "pool.ray_tracing",
                "read-backs" => "pool.read_back",
                "sharpening" => "pool.sharpen",
                "streamed textures" => "pool.streamed",
                "texture objects" => "pool.textures",
                "upload, staging" => "pool.upload",
                "Render" => "hud.render",
                "Limiter" => "hud.limit",
                "busiest thread" => "hud.busiest",
                "measuring..." => "hud.wait",

                "close background apps" => "tip.close",
                "clears by itself" => "tip.wait",
                "no higher cap in F10" => "tip.max",
                "raise the cap in F10" => "tip.raise",
                "turn off Neural Rendering" => "tip.nr",
                "enable Frame Gen" | "Frame Gen; graphics won't help" => "tip.fg",
                "lower DLSS or resolution" => "tip.res",
                "off NR or lower Texture detail"
                | "lower Texture detail or off RR"
                | "lower Texture detail or DLSS" => "tip.textures",
                "VRAM full" => "notice.vram",
                "DXGI budget" => "live.budget",
                "input age" => "live.input",
                "warp gpu" => "live.gpu",
                "FG unsupported" => "live.fg",
                "field refused" => "live.refused",
                "off: stretched" => "live.stretch",
                "calibrating mouse" => "live.mouse",
                _ => "",
            };
            let mut value = if !key.is_empty() {
                text(key).to_owned()
            } else if let Some(v) = span.text.strip_prefix("used ") {
                if let Some((used, target)) = v.split_once("  target ") {
                    let long = format!("{used}  {} {target}", text("live.target"));
                    if display_width(&long) <= 25 {
                        long
                    } else {
                        format!("{used} / {target}")
                    }
                } else {
                    v.to_owned()
                }
            } else if span.text == "frame warp" {
                "Frame Warp".into()
            } else if span.text == "no latewarp DLL" {
                format!("DLL: {}", text("menu.choice.off"))
            } else if span.text == "NGX failed" {
                format!("NGX: {}", text("live.error"))
            } else if span.text == "off with FG (env)" {
                format!("FG: {} (env)", text("menu.choice.off"))
            } else if span.text == "Reflex 2 ready" {
                format!("Reflex 2: {}", text("live.ready"))
            } else if let Some(v) = span.text.strip_suffix(" deg") {
                format!("{v}°")
            } else if let Some(n) = span.text.strip_suffix(" pipelines left") {
                format!("{}: {n}", text("hud.pipes"))
            } else if let Some(n) = span.text.strip_prefix("FPS cap ") {
                format!("{n} FPS")
            } else if let Some(n) = span.text.strip_suffix(" GB left") {
                format!("{} GB", n.replace("shared ", "GPU "))
            } else if let Some(n) = span.text.strip_suffix(" busy") {
                n.to_owned()
            } else if let Some((now, queued)) = span
                .text
                .strip_suffix(" queued")
                .and_then(|v| v.split_once(" now, "))
            {
                let detail = larp_core::i18n::format("perf.compiling_detail", &[&now, &queued]);
                if display_width(&detail) + display_width(text("perf.compiling")) + 1 <= end {
                    detail
                } else {
                    format!("{now} + {queued}")
                }
            } else if let Some(pair) = span
                .text
                .strip_suffix(" queued")
                .filter(|p| p.contains(" + "))
            {
                pair.to_owned()
            } else if let Some(n) = span.text.strip_suffix(" left").filter(|p| !p.contains(' ')) {
                n.to_owned()
            } else {
                end = at.saturating_sub(1);
                continue;
            };
            if right {
                span.column = end.saturating_sub(display_width(&value)) as u16;
            }
            let width = end.saturating_sub(span.column as usize);
            if display_width(&value) > width {
                while display_width(&value) >= width && !value.is_empty() {
                    value.pop();
                }
                if width > 0 {
                    value.push('…');
                }
            }
            span.text = value;
            end = (span.column as usize).saturating_sub(1);
        }
    }
}
