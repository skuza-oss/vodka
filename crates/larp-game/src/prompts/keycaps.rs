//! Circular keyboard caps and font-independent key symbols.

use larp_formats::gfx::{Contour, Edge, Point};
use super::Glyph;

pub(super) const MOUSE_LEFT: char = '\u{E000}';
pub(super) const MOUSE_RIGHT: char = '\u{E001}';
pub(super) const MOUSE_MIDDLE: char = '\u{E002}';

pub(super) fn single_mouse(keys: &[&str]) -> bool {
    matches!(keys, ["LMB" | "RMB" | "MMB"])
}

/// Visual names are kept separate from input binding labels and icon mappings.
pub(super) fn visual_label(key: &str) -> &str {
    match key {
        "LMB" => "\u{E000}",
        "RMB" => "\u{E001}",
        "MMB" => "\u{E002}",
        "Enter" | "\u{21B5}" => "\u{21B5}",
        "Backspace" | "\u{232B}" | "BACK" => "BACK",
        "Tab" => "Tab",
        "Shift" => "\u{21E7}",
        "LShift" => "L\n\u{21E7}",
        "RShift" => "R\n\u{21E7}",
        "LCtrl" => "L\nCtrl",
        "RCtrl" => "R\nCtrl",
        "LAlt" => "L\nAlt",
        "RAlt" => "R\nAlt",
        "Num0" => "NUM\n0", "Num1" => "NUM\n1", "Num2" => "NUM\n2",
        "Num3" => "NUM\n3", "Num4" => "NUM\n4", "Num5" => "NUM\n5",
        "Num6" => "NUM\n6", "Num7" => "NUM\n7", "Num8" => "NUM\n8", "Num9" => "NUM\n9",
        "Num*" => "NUM\n*", "Num+" => "NUM\n+", "Num-" => "NUM\n-",
        "Num." => "NUM\n.", "Num/" => "NUM\n/",
        "Space" => "\u{2423}",
        "Caps" => "CAPS\nLOCK",
        "PgUp" => "PAGE\nUP",
        "PgDn" => "PAGE\nDN",
        "Delete" => "Del",
        _ => key,
    }
}

/// Four direction keys retain their two-by-two arrangement. A long single
/// key name uses two centred rows rather than shrinking one long row.
pub(super) fn label_rows(keys: &[&str]) -> Vec<String> {
    let visual: Vec<&str> = keys.iter().map(|key| visual_label(key)).collect();
    if keys.len() == 4 {
        return visual.chunks(2).map(|keys| keys.concat().replace('\n', "")).collect();
    }
    let text = visual.concat();
    if text.contains('\n') {
        return text.lines().map(str::to_owned).collect();
    }
    if keys.len() == 1 && text.chars().count() > 6 {
        if let Some((first, second)) = text.rsplit_once(' ') {
            return vec![first.to_owned(), second.to_owned()];
        }
        let characters: Vec<char> = text.chars().collect();
        let middle = characters.len().div_ceil(2);
        return vec![characters[..middle].iter().collect(), characters[middle..].iter().collect()];
    }
    vec![text]
}

/// Key symbols drawn directly as outlines, so the SWF does not depend on a
/// host font having Unicode key signs. Coordinates below are y down in one em.
pub(super) fn symbol_glyph(character: char) -> Option<Glyph> {
    match character {
        MOUSE_LEFT => return Some(mouse_glyph(MouseButton::Left)),
        MOUSE_RIGHT => return Some(mouse_glyph(MouseButton::Right)),
        MOUSE_MIDDLE => return Some(mouse_glyph(MouseButton::Middle)),
        _ => {}
    }
    let polygon = |points: &[[f64; 2]]| {
        let point = |[x, y]: [f64; 2]| [x, 1.0 - y];
        let start = point(points[0]);
        let edges = points[1..].iter().copied().map(|p| Edge::Line(point(p)))
            .chain([Edge::Line(start)]).collect();
        Contour { start, edges }
    };
    let hole = |points: &[[f64; 2]]| {
        let reversed: Vec<_> = points.iter().rev().copied().collect();
        polygon(&reversed)
    };
    let contours = match character {
        // Return: vertical shaft, a right-angle bend, and a leftward arrow.
        '\u{21B5}' => vec![polygon(&[
            [0.80, 0.08], [0.94, 0.08], [0.94, 0.72], [0.32, 0.72],
            [0.32, 0.94], [0.04, 0.64], [0.32, 0.34], [0.32, 0.56], [0.80, 0.56],
        ])],
        // Tab: arrow to a distinct stop bar.
        '\u{21E5}' => vec![
            polygon(&[[0.05, 0.42], [0.55, 0.42], [0.55, 0.20], [0.79, 0.50],
                [0.55, 0.80], [0.55, 0.58], [0.05, 0.58]]),
            polygon(&[[0.84, 0.10], [0.96, 0.10], [0.96, 0.90], [0.84, 0.90]]),
        ],
        // Shift is an outlined upward key, unlike the plain Up arrow.
        '\u{21E7}' => vec![
            polygon(&[[0.50, 0.06], [0.93, 0.48], [0.71, 0.48], [0.71, 0.95],
                [0.29, 0.95], [0.29, 0.48], [0.07, 0.48]]),
            hole(&[[0.50, 0.25], [0.63, 0.38], [0.59, 0.38], [0.59, 0.82],
                [0.41, 0.82], [0.41, 0.38], [0.37, 0.38]]),
        ],
        // Space: the open-topped space-bar slot.
        '\u{2423}' => vec![polygon(&[[0.05, 0.36], [0.20, 0.36], [0.20, 0.64],
            [0.80, 0.64], [0.80, 0.36], [0.95, 0.36], [0.95, 0.80], [0.05, 0.80]])],
        _ => return None,
    };
    Some(Glyph { contours, advance_ems: 1.0 })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MouseButton { Left, Right, Middle }

fn rounded_box(middle: [f64; 2], half: [f64; 2], radius: f64) -> Contour<[f64; 2]> {
    let [x, y] = middle;
    let (left, right, top, bottom) = (x - half[0], x + half[0], y - half[1], y + half[1]);
    let corner = |control: [f64; 2], to: [f64; 2]| Edge::Curve { control, to };
    let start = [left + radius, top];
    Contour { start, edges: vec![
        Edge::Line([right - radius, top]), corner([right, top], [right, top + radius]),
        Edge::Line([right, bottom - radius]), corner([right, bottom], [right - radius, bottom]),
        Edge::Line([left + radius, bottom]), corner([left, bottom], [left, bottom - radius]),
        Edge::Line([left, top + radius]), corner([left, top], start),
    ] }
}

fn reversed(contour: &Contour<[f64; 2]>) -> Contour<[f64; 2]> {
    let mut points = vec![contour.start];
    points.extend(contour.edges.iter().map(|edge| match *edge {
        Edge::Line(to) | Edge::Curve { to, .. } => to,
    }));
    let edges = contour.edges.iter().enumerate().rev().map(|(index, edge)| match *edge {
        Edge::Line(_) => Edge::Line(points[index]),
        Edge::Curve { control, .. } => Edge::Curve { control, to: points[index] },
    }).collect();
    Contour { start: *points.last().unwrap_or(&contour.start), edges }
}

/// Original Larp mouse artwork: a solid rim, white cutouts for inactive
/// buttons, and the selected left/right/wheel area filled black.
fn mouse_glyph(button: MouseButton) -> Glyph {
    const WIDTH: f64 = 0.74;
    const CENTER_X: f64 = WIDTH / 2.0;
    let curve = |control, to| Edge::Curve { control, to };
    let outer = rounded_box([CENTER_X, 0.50], [CENTER_X, 0.50], 0.29);
    let upper_left = Contour { start: [0.334, 0.067], edges: vec![
        Edge::Line([0.292, 0.067]), curve([0.068, 0.067], [0.068, 0.294]),
        Edge::Line([0.068, 0.375]), Edge::Line([0.272, 0.375]), Edge::Line([0.272, 0.281]),
        curve([0.272, 0.225], [0.334, 0.199]), Edge::Line([0.334, 0.067]),
    ] };
    let lower = Contour { start: [0.068, 0.44], edges: vec![
        Edge::Line([0.068, 0.71]), curve([0.068, 0.931], [0.294, 0.931]),
        Edge::Line([0.446, 0.931]), curve([0.672, 0.931], [0.672, 0.71]),
        Edge::Line([0.672, 0.44]), Edge::Line([0.463, 0.44]),
        curve([0.443, 0.503], [CENTER_X, 0.503]), curve([0.297, 0.503], [0.277, 0.44]),
        Edge::Line([0.068, 0.44]),
    ] };
    let mut contours = vec![outer, lower];
    if button != MouseButton::Right {
        let mirrored = upper_left.map(|[x, y]| [WIDTH - x, y]);
        contours.push(reversed(&mirrored));
    }
    if button != MouseButton::Left { contours.push(upper_left); }
    if button != MouseButton::Middle {
        let wheel = rounded_box([CENTER_X, 0.347], [0.036, 0.091], 0.035);
        contours.push(reversed(&wheel));
    }
    Glyph { contours: contours.iter().map(|contour| contour.map(|[x, y]| [x, -y])).collect(),
        advance_ems: WIDTH + 0.10 }
}

/// The original white disc's outline: eight quadratic curves, clockwise.
/// The icon movie's shape supplies the white fill and a separate black label.
pub(super) fn cap(cell_twips: i32, margin_twips: i32) -> Contour {
    let middle = [f64::from(cell_twips) / 2.0; 2];
    let radius = f64::from(cell_twips / 2 - margin_twips);
    circle(middle, radius).map(|[x, y]| Point {
        x: x.round() as i32,
        y: y.round() as i32,
    })
}

fn circle(middle: [f64; 2], radius: f64) -> Contour<[f64; 2]> {
    const CURVES: u32 = 8;
    let step = std::f64::consts::TAU / f64::from(CURVES);
    let reach = radius / (step / 2.0).cos();
    let at = |angle: f64, from: f64| [
        middle[0] + from * angle.cos(),
        middle[1] + from * angle.sin(),
    ];
    let start = at(0.0, radius);
    let edges = (1..=CURVES).map(|index| Edge::Curve {
        control: at((f64::from(index) - 0.5) * step, reach),
        to: if index == CURVES { start } else { at(f64::from(index) * step, radius) },
    }).collect();
    Contour { start, edges }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_round_cap_keeps_its_cell_and_has_no_square_edges() {
        let outline = cap(1280, 50);
        assert_eq!(outline.start, Point { x: 1230, y: 640 });
        assert_eq!(outline.edges.len(), 8);
        assert!(outline.edges.iter().all(|edge| matches!(edge, Edge::Curve { .. })));
        for point in [Point { x: 640, y: 1230 }, Point { x: 50, y: 640 }, Point { x: 640, y: 50 }] {
            assert!(outline.points().any(|p| p == point));
        }
        assert!(matches!(outline.edges.last(), Some(Edge::Curve { to, .. }) if *to == outline.start));
        assert!(outline.points().all(|p| (50..=1230).contains(&p.x) && (50..=1230).contains(&p.y)));
    }

    #[test]
    fn circular_caps_leave_the_original_label_square_inside_the_white_fill() {
        // Both long single-key labels and grouped WASD/IJKL labels are fitted
        // inside this square by the unchanged prompt font placement routine.
        let radius: i32 = 1280 / 2 - 50;
        for point in [Point { x: 250, y: 250 }, Point { x: 1030, y: 250 },
            Point { x: 1030, y: 1030 }, Point { x: 250, y: 1030 }]
        {
            assert!((point.x - 640).pow(2) + (point.y - 640).pow(2) < radius.pow(2));
        }
    }

    #[test]
    fn long_key_names_use_two_rows_and_backspace_uses_unambiguous_back_text() {
        assert_eq!(visual_label("\u{232B}"), "BACK");
        assert_eq!(visual_label("Backspace"), "BACK");
        assert_eq!(label_rows(&["BACK"]), ["BACK"]);
        assert_eq!(label_rows(&["Caps"]), ["CAPS", "LOCK"]);
        assert_eq!(label_rows(&["PgUp"]), ["PAGE", "UP"]);
        assert_eq!(label_rows(&["PgDn"]), ["PAGE", "DN"]);
        assert_eq!(label_rows(&["MOUSE 4"]), ["MOUSE", "4"]);
        assert_eq!(label_rows(&["Num9"]), ["NUM", "9"]);
        assert_eq!(label_rows(&["RCtrl"]), ["R", "Ctrl"]);
        assert_eq!(label_rows(&["LShift"]), ["L", "\u{21E7}"]);
        assert_eq!(label_rows(&["W", "A", "S", "D"]), ["WA", "SD"]);
        assert_eq!(label_rows(&["I", "J", "K", "L"]), ["IJ", "KL"]);
        assert!(symbol_glyph('\u{232B}').is_none());
    }

    #[test]
    fn return_tab_shift_and_space_have_closed_font_independent_outlines() {
        for character in ['\u{21B5}', '\u{21E5}', '\u{21E7}', '\u{2423}'] {
            let glyph = symbol_glyph(character).unwrap();
            assert!(!glyph.contours.is_empty());
            for contour in &glyph.contours {
                assert!(matches!(contour.edges.last(), Some(Edge::Line(to)) if *to == contour.start));
                assert!(contour.points().all(|[x, y]| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)));
            }
        }
        assert_ne!(symbol_glyph('\u{21B5}'), symbol_glyph('\u{21E7}'));
        assert_eq!(symbol_glyph('\u{21E5}').unwrap().contours.len(), 2, "Tab includes its stop bar");
        assert_eq!(symbol_glyph('\u{21E7}').unwrap().contours.len(), 2, "Shift has a hollow interior");
    }

    #[test]
    fn mouse_buttons_have_distinct_original_outlines_without_font_glyphs() {
        let outlines = ["LMB", "RMB", "MMB"].map(|key| {
            assert!(single_mouse(&[key]));
            let character = visual_label(key).chars().next().unwrap();
            symbol_glyph(character).unwrap()
        });
        assert_ne!(outlines[0], outlines[1]);
        assert_ne!(outlines[0], outlines[2]);
        assert_ne!(outlines[1], outlines[2]);
        assert!(!single_mouse(&["LMB", "W"]));
    }

    #[test]
    fn mouse_outline_fills_only_the_active_button_black() {
        // Probe away from the quadratic edges, using their endpoints to
        // compute winding just as the original Larp regression did.
        let black = |glyph: &Glyph, x: f64, y: f64| {
            let y = -y;
            let mut winding = 0;
            for contour in &glyph.contours {
                let mut from = contour.start;
                for edge in &contour.edges {
                    let to = edge.points()[1];
                    if (from[1] > y) != (to[1] > y) {
                        let crossing = from[0] + (to[0] - from[0]) * (y - from[1]) / (to[1] - from[1]);
                        if crossing > x { winding += if to[1] > from[1] { 1 } else { -1 }; }
                    }
                    from = to;
                }
            }
            winding != 0
        };
        for (character, pressed) in [(MOUSE_LEFT, [true, false, false]),
            (MOUSE_RIGHT, [false, true, false]), (MOUSE_MIDDLE, [false, false, true])]
        {
            let glyph = symbol_glyph(character).unwrap();
            assert_eq!([[0.17, 0.31], [0.57, 0.31], [0.37, 0.34]]
                .map(|[x, y]| black(&glyph, x, y)), pressed);
            assert!(black(&glyph, 0.03, 0.54));
            assert!(black(&glyph, 0.37, 0.12));
            assert!(black(&glyph, 0.17, 0.41));
            assert!(!black(&glyph, 0.37, 0.70));
        }
    }
}
