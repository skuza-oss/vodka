//! The overlay's font: our own glyphs for the Latin and Cyrillic characters,
//! five pixels wide and nine high (seven above the baseline, two below
//! it), drawn here by hand. `#` is a pixel set; rows top to bottom, split
//! by `/`. [`glyph`] smooths them to ten by eighteen (Scale2x), which
//! rounds the diagonals.

/// Glyphs from 0x20 (space) to 0x7E (tilde).
const GLYPHS: [&str; 95] = [
    "...../...../...../...../...../...../...../...../.....", // space
    "..#../..#../..#../..#../..#../...../..#../...../.....", // !
    ".#.#./.#.#./...../...../...../...../...../...../.....", // "
    ".#.#./.#.#./#####/.#.#./#####/.#.#./.#.#./...../.....", // #
    "..#../.####/#.#../.###./..#.#/####./..#../...../.....", // $
    "##.../##..#/...#./..#../.#.../#..##/...##/...../.....", // %
    ".##../#..#./#.#../.#.../#.#.#/#..#./.##.#/...../.....", // &
    "..#../..#../...../...../...../...../...../...../.....", // '
    "...#./..#../.#.../.#.../.#.../..#../...#./...../.....", // (
    ".#.../..#../...#./...#./...#./..#../.#.../...../.....", // )
    "...../..#../#.#.#/.###./#.#.#/..#../...../...../.....", // *
    "...../..#../..#../#####/..#../..#../...../...../.....", // +
    "...../...../...../...../...../..#../..#../.#.../.....", // ,
    "...../...../...../#####/...../...../...../...../.....", // -
    "...../...../...../...../...../...../..#../...../.....", // .
    "...../....#/...#./..#../.#.../#..../...../...../.....", // /
    ".###./#...#/#..##/#.#.#/##..#/#...#/.###./...../.....", // 0
    "..#../.##../..#../..#../..#../..#../.###./...../.....", // 1
    ".###./#...#/....#/...#./..#../.#.../#####/...../.....", // 2
    "#####/...#./..#../...#./....#/#...#/.###./...../.....", // 3
    "...#./..##./.#.#./#..#./#####/...#./...#./...../.....", // 4
    "#####/#..../####./....#/....#/#...#/.###./...../.....", // 5
    "..##./.#.../#..../####./#...#/#...#/.###./...../.....", // 6
    "#####/....#/...#./..#../.#.../.#.../.#.../...../.....", // 7
    ".###./#...#/#...#/.###./#...#/#...#/.###./...../.....", // 8
    ".###./#...#/#...#/.####/....#/...#./.##../...../.....", // 9
    "...../...../..#../...../...../..#../...../...../.....", // :
    "...../...../..#../...../...../..#../.#.../...../.....", // ;
    "...#./..#../.#.../#..../.#.../..#../...#./...../.....", // <
    "...../...../#####/...../#####/...../...../...../.....", // =
    ".#.../..#../...#./....#/...#./..#../.#.../...../.....", // >
    ".###./#...#/....#/...#./..#../...../..#../...../.....", // ?
    ".###./#...#/....#/.##.#/#.#.#/#.#.#/.###./...../.....", // @
    ".###./#...#/#...#/#####/#...#/#...#/#...#/...../.....", // A
    "####./#...#/#...#/####./#...#/#...#/####./...../.....", // B
    ".###./#...#/#..../#..../#..../#...#/.###./...../.....", // C
    "###../#..#./#...#/#...#/#...#/#..#./###../...../.....", // D
    "#####/#..../#..../####./#..../#..../#####/...../.....", // E
    "#####/#..../#..../####./#..../#..../#..../...../.....", // F
    ".###./#...#/#..../#.###/#...#/#...#/.####/...../.....", // G
    "#...#/#...#/#...#/#####/#...#/#...#/#...#/...../.....", // H
    ".###./..#../..#../..#../..#../..#../.###./...../.....", // I
    "..###/...#./...#./...#./...#./#..#./.##../...../.....", // J
    "#...#/#..#./#.#../##.../#.#../#..#./#...#/...../.....", // K
    "#..../#..../#..../#..../#..../#..../#####/...../.....", // L
    "#...#/##.##/#.#.#/#.#.#/#...#/#...#/#...#/...../.....", // M
    "#...#/#...#/##..#/#.#.#/#..##/#...#/#...#/...../.....", // N
    ".###./#...#/#...#/#...#/#...#/#...#/.###./...../.....", // O
    "####./#...#/#...#/####./#..../#..../#..../...../.....", // P
    ".###./#...#/#...#/#...#/#.#.#/#..#./.##.#/...../.....", // Q
    "####./#...#/#...#/####./#.#../#..#./#...#/...../.....", // R
    ".####/#..../#..../.###./....#/....#/####./...../.....", // S
    "#####/..#../..#../..#../..#../..#../..#../...../.....", // T
    "#...#/#...#/#...#/#...#/#...#/#...#/.###./...../.....", // U
    "#...#/#...#/#...#/#...#/#...#/.#.#./..#../...../.....", // V
    "#...#/#...#/#...#/#.#.#/#.#.#/#.#.#/.#.#./...../.....", // W
    "#...#/#...#/.#.#./..#../.#.#./#...#/#...#/...../.....", // X
    "#...#/#...#/#...#/.#.#./..#../..#../..#../...../.....", // Y
    "#####/....#/...#./..#../.#.../#..../#####/...../.....", // Z
    ".###./.#.../.#.../.#.../.#.../.#.../.###./...../.....", // [
    "...../#..../.#.../..#../...#./....#/...../...../.....", // backslash
    ".###./...#./...#./...#./...#./...#./.###./...../.....", // ]
    "..#../.#.#./#...#/...../...../...../...../...../.....", // ^
    "...../...../...../...../...../...../#####/...../.....", // _
    ".#.../..#../...../...../...../...../...../...../.....", // `
    "...../...../.###./....#/.####/#...#/.####/...../.....", // a
    "#..../#..../#.##./##..#/#...#/#...#/####./...../.....", // b
    "...../...../.###./#..../#..../#...#/.###./...../.....", // c
    "....#/....#/.##.#/#..##/#...#/#...#/.####/...../.....", // d
    "...../...../.###./#...#/#####/#..../.###./...../.....", // e
    "..##./.#..#/.#.../###../.#.../.#.../.#.../...../.....", // f
    "...../...../.####/#...#/#...#/#...#/.####/....#/.###.", // g
    "#..../#..../#.##./##..#/#...#/#...#/#...#/...../.....", // h
    "..#../...../.##../..#../..#../..#../.###./...../.....", // i
    "...#./...../..##./...#./...#./...#./...#./#..#./.##..", // j
    "#..../#..../#..#./#.#../##.../#.#../#..#./...../.....", // k
    ".##../..#../..#../..#../..#../..#../.###./...../.....", // l
    "...../...../##.#./#.#.#/#.#.#/#.#.#/#.#.#/...../.....", // m
    "...../...../#.##./##..#/#...#/#...#/#...#/...../.....", // n
    "...../...../.###./#...#/#...#/#...#/.###./...../.....", // o
    "...../...../####./#...#/#...#/#...#/####./#..../#....", // p
    "...../...../.####/#...#/#...#/#...#/.####/....#/....#", // q
    "...../...../#.##./##..#/#..../#..../#..../...../.....", // r
    "...../...../.###./#..../.###./....#/####./...../.....", // s
    ".#.../.#.../###../.#.../.#.../.#..#/..##./...../.....", // t
    "...../...../#...#/#...#/#...#/#..##/.##.#/...../.....", // u
    "...../...../#...#/#...#/#...#/.#.#./..#../...../.....", // v
    "...../...../#...#/#...#/#.#.#/#.#.#/.#.#./...../.....", // w
    "...../...../#...#/.#.#./..#../.#.#./#...#/...../.....", // x
    "...../...../#...#/#...#/#...#/#...#/.####/....#/.###.", // y
    "...../...../#####/...#./..#../.#.../#####/...../.....", // z
    "...#./..#../..#../.#.../..#../..#../...#./...../.....", // {
    "..#../..#../..#../..#../..#../..#../..#../...../.....", // |
    ".#.../..#../..#../...#./..#../..#../.#.../...../.....", // }
    "...../...../.#.../#.#.#/...#./...../...../...../.....", // ~
];

/// A glyph's size before smoothing.
pub(crate) const WIDTH: usize = 5;
pub(crate) const HEIGHT: usize = 9;

/// Smoothed glyph height in unscaled overlay pixels (`2 * HEIGHT`).
pub(crate) const GLYPH_H: usize = 2 * HEIGHT;
/// Smoothed ASCII glyph width (`2 * WIDTH`).
pub(crate) const NARROW_W: usize = 2 * WIDTH;
/// Wide (CJK / fullwidth) glyph width inside two 12px cells (`24px` total, `22px` glyph + `1px` side margin).
pub(crate) const WIDE_W: usize = 22;

use super::char_width;

/// Rasterized grayscale coverage (`0..=255`) for one glyph.
pub(crate) struct Glyph {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) alpha: Vec<u8>,
}

impl Glyph {
    #[inline]
    pub(crate) fn at(&self, x: usize, y: usize) -> u8 {
        self.alpha[y * self.width + x]
    }
}

/// The glyph of `c` as rows of bits (bit 4 the left column), a box for
/// what the font does not have.
fn rows(c: char) -> [u8; HEIGHT] {
    if let Some(bitmap) = russian(c).or_else(|| accented(c)) {
        return bitmap;
    }
    let code = c as u32;
    if !(0x20..0x7F).contains(&code) {
        return [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F, 0, 0];
    }
    let mut out = [0u8; HEIGHT];
    for (row, text) in GLYPHS[(code - 0x20) as usize]
        .split('/')
        .enumerate()
        .take(HEIGHT)
    {
        out[row] = text
            .bytes()
            .fold(0, |bits, b| (bits << 1) | u8::from(b == b'#'));
    }
    out
}

/// The glyph of `c` smoothed to twice its size: `2 * HEIGHT` rows of
/// `2 * WIDTH` pixels, true where set.
fn bitmap_glyph(c: char) -> [[bool; NARROW_W]; GLYPH_H] {
    let rows = rows(c);
    let at = |x: isize, y: isize| {
        (0..WIDTH as isize).contains(&x)
            && (0..HEIGHT as isize).contains(&y)
            && rows[y as usize] >> (WIDTH as isize - 1 - x) & 1 != 0
    };
    let mut out = [[false; NARROW_W]; GLYPH_H];
    for y in 0..HEIGHT as isize {
        for x in 0..WIDTH as isize {
            // Scale2x: each pixel becomes four, a corner taking the colour
            // of the two neighbours beside it when those agree and the two
            // across disagree.
            let p = at(x, y);
            let (up, left, right, down) = (at(x, y - 1), at(x - 1, y), at(x + 1, y), at(x, y + 1));
            let e0 = if left == up && left != down && up != right {
                up
            } else {
                p
            };
            let e1 = if up == right && up != left && right != down {
                right
            } else {
                p
            };
            let e2 = if down == left && down != right && left != up {
                left
            } else {
                p
            };
            let e3 = if right == down && right != up && down != left {
                down
            } else {
                p
            };
            let (ox, oy) = (2 * x as usize, 2 * y as usize);
            out[oy][ox] = e0;
            out[oy][ox + 1] = e1;
            out[oy + 1][ox] = e2;
            out[oy + 1][ox + 1] = e3;
        }
    }
    out
}

fn box_glyph() -> Glyph {
    let grid = bitmap_glyph('\0');
    let mut alpha = Vec::with_capacity(NARROW_W * GLYPH_H);
    for row in grid {
        for on in row {
            alpha.push(if on { 255 } else { 0 });
        }
    }
    Glyph {
        width: NARROW_W,
        height: GLYPH_H,
        alpha,
    }
}

#[cfg(windows)]
fn rasterize_gdi(c: char) -> Option<Glyph> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
        DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC,
        DeleteObject, DrawTextW, FF_SWISS, FW_NORMAL, GdiFlush, OUT_TT_PRECIS, SelectObject,
        SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::core::w;

    let width = if char_width(c) == 2 { WIDE_W } else { NARROW_W };
    let height = GLYPH_H;

    // SAFETY: Win32 GDI calls on a private memory DC and DIB section; every
    // created object is unselected and deleted before returning.
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            return None;
        }
        let old_bmp = SelectObject(hdc, hbmp.into());
        // CJK / fullwidth from Microsoft YaHei UI; Latin accents, Greek and
        // other fallback characters from Segoe UI.
        let face = if char_width(c) == 2 {
            w!("Microsoft YaHei UI")
        } else {
            w!("Segoe UI")
        };
        let hfont = CreateFontW(
            -16,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            face,
        );
        let old_font = if !hfont.is_invalid() {
            Some(SelectObject(hdc, hfont.into()))
        } else {
            None
        };

        let count = width * height;
        std::ptr::write_bytes(bits.cast::<u8>(), 0, count * 4);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));

        let mut utf16 = [0u16; 2];
        let slice = c.encode_utf16(&mut utf16);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        let _ = DrawTextW(
            hdc,
            slice,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let _ = GdiFlush();

        let raw = std::slice::from_raw_parts(bits.cast::<u8>(), count * 4);
        let mut alpha = Vec::with_capacity(count);
        for px in raw.chunks_exact(4) {
            // BGRA: pick the max channel as antialiased coverage.
            alpha.push(px[0].max(px[1]).max(px[2]));
        }

        if let Some(prev) = old_font {
            SelectObject(hdc, prev);
        }
        if !hfont.is_invalid() {
            let _ = DeleteObject(hfont.into());
        }
        SelectObject(hdc, old_bmp);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc);

        Some(Glyph {
            width,
            height,
            alpha,
        })
    }
}

#[cfg(not(windows))]
fn rasterize_gdi(_c: char) -> Option<Glyph> {
    None
}

/// Most glyphs the cache keeps: past it the cache starts over (glyphs in use
/// stay alive through their `Arc`s). Far more than a menu's text needs.
const CACHE_MAX: usize = 4096;

// GNU Unifont 16.0.04 subset, see overlay-cjk-OFL.txt. Sorted big-endian
// BMP code points followed by 16 bitmap rows (8px rows zero-extended).
fn overlay_bitmap(c: char) -> Option<Glyph> {
    let code = u16::try_from(c as u32).ok()?;
    let (records, _) = include_bytes!("overlay-cjk.bin").as_chunks::<34>();
    let index = records.binary_search_by_key(&code, |r| u16::from_be_bytes([r[0], r[1]])).ok()?;
    let (width, pixels) = if char_width(c) == 2 { (WIDE_W, 16) } else { (NARROW_W, 8) };
    let mut alpha = vec![0; width * GLYPH_H];
    for (y, row) in records[index][2..].chunks_exact(2).enumerate() {
        let bits = u16::from_be_bytes([row[0], row[1]]);
        for x in 0..pixels {
            if bits & (1 << (pixels - 1 - x)) != 0 {
                alpha[(y + 1) * width + (width - pixels) / 2 + x] = 255;
            }
        }
    }
    Some(Glyph { width, height: GLYPH_H, alpha })
}

/// Cache built-in pixel glyphs and fall back to GDI for extra characters.
pub(crate) fn glyph(c: char) -> std::sync::Arc<Glyph> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    static CACHE: Mutex<Option<HashMap<char, Arc<Glyph>>>> = Mutex::new(None);
    // Held while a glyph is made, so two threads asking for the same new
    // character rasterize it once; lookups of cached ones do not wait on it.
    static MAKING: Mutex<()> = Mutex::new(());
    let cached = || CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&c).cloned());
    if let Some(hit) = cached() {
        return hit;
    }
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cached() {
        return hit;
    }
    let arc = Arc::new(make_glyph(c));
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if map.len() >= CACHE_MAX {
        map.clear();
    }
    map.insert(c, Arc::clone(&arc));
    arc
}

fn make_glyph(c: char) -> Glyph {
    if (0x20..0x7F).contains(&(c as u32)) || russian(c).is_some() || accented(c).is_some() {
        let grid = bitmap_glyph(c);
        let mut alpha = Vec::with_capacity(NARROW_W * GLYPH_H);
        for row in grid {
            for on in row {
                alpha.push(if on { 255 } else { 0 });
            }
        }
        Glyph {
            width: NARROW_W,
            height: GLYPH_H,
            alpha,
        }
    } else {
        overlay_bitmap(c).or_else(|| rasterize_gdi(c)).unwrap_or_else(box_glyph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_catalogs_use_pixel_glyphs() {
        for catalog in [include_str!("../../../../locales/zh-CN.json"), include_str!("../../../../locales/zh-TW.json")] {
            for c in catalog.chars().filter(|c| !c.is_ascii()) {
                let g = overlay_bitmap(c).unwrap_or_else(|| panic!("missing {c}"));
                assert!(g.alpha.contains(&255), "{c}");
                assert!(g.alpha.iter().all(|&a| a == 0 || a == 255));
            }
        }
    }

    #[test]
    fn cjk_glyphs_are_wide() {
        assert_eq!(char_width('A'), 1);
        assert_eq!(char_width('设'), 2);
        assert_eq!(super::super::display_width("设置 Settings"), 4 + 1 + 8);
        let g = glyph('设');
        assert_eq!(g.width, WIDE_W);
        assert_eq!(g.height, GLYPH_H);
        assert!(
            g.alpha.iter().any(|&a| a > 128),
            "expected non-empty rasterized Chinese glyph"
        );
    }

    #[test]
    fn a_glyph_is_made_once_and_shared() {
        let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(|| glyph('置'))).collect();
        let glyphs: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        assert!(glyphs.windows(2).all(|w| std::sync::Arc::ptr_eq(&w[0], &w[1])));
        assert!(std::sync::Arc::ptr_eq(&glyph('A'), &glyph('A')));
    }
}

fn russian(c: char) -> Option<[u8; HEIGHT]> {
    Some(match c {
        'А' => [14, 17, 17, 17, 31, 17, 17, 0, 0],
        'Б' => [31, 16, 16, 30, 17, 17, 30, 0, 0],
        'В' => [30, 17, 17, 30, 17, 17, 30, 0, 0],
        'Г' => [31, 16, 16, 16, 16, 16, 16, 0, 0],
        'Д' => [7, 9, 9, 9, 9, 31, 17, 0, 0],
        'Е' => [31, 16, 16, 30, 16, 16, 31, 0, 0],
        'Ё' => [10, 0, 31, 16, 30, 16, 31, 0, 0],
        'Ж' => [21, 21, 21, 14, 21, 21, 21, 0, 0],
        'З' => [14, 17, 1, 6, 1, 17, 14, 0, 0],
        'И' => [17, 17, 19, 21, 25, 17, 17, 0, 0],
        'Й' => [10, 4, 17, 19, 21, 17, 17, 0, 0],
        'К' => [17, 18, 20, 24, 20, 18, 17, 0, 0],
        'Л' => [7, 9, 9, 9, 9, 9, 17, 0, 0],
        'М' => [17, 27, 21, 21, 17, 17, 17, 0, 0],
        'Н' => [17, 17, 17, 31, 17, 17, 17, 0, 0],
        'О' => [14, 17, 17, 17, 17, 17, 14, 0, 0],
        'П' => [31, 17, 17, 17, 17, 17, 17, 0, 0],
        'Р' => [30, 17, 17, 30, 16, 16, 16, 0, 0],
        'С' => [14, 17, 16, 16, 16, 17, 14, 0, 0],
        'Т' => [31, 4, 4, 4, 4, 4, 4, 0, 0],
        'У' => [17, 17, 17, 15, 1, 1, 14, 0, 0],
        'Ф' => [4, 14, 21, 21, 21, 14, 4, 0, 0],
        'Х' => [17, 17, 10, 4, 10, 17, 17, 0, 0],
        'Ц' => [18, 18, 18, 18, 18, 31, 1, 0, 0],
        'Ч' => [17, 17, 17, 15, 1, 1, 1, 0, 0],
        'Ш' => [21, 21, 21, 21, 21, 21, 31, 0, 0],
        'Щ' => [21, 21, 21, 21, 21, 31, 1, 0, 0],
        'Ъ' => [24, 8, 8, 14, 9, 9, 14, 0, 0],
        'Ы' => [17, 17, 17, 29, 21, 21, 29, 0, 0],
        'Ь' => [16, 16, 16, 30, 17, 17, 30, 0, 0],
        'Э' => [14, 17, 1, 7, 1, 17, 14, 0, 0],
        'Ю' => [18, 21, 21, 29, 21, 21, 18, 0, 0],
        'Я' => [15, 17, 17, 15, 5, 9, 17, 0, 0],
        'а' => [0, 0, 14, 1, 15, 17, 15, 0, 0],
        'б' => [3, 12, 16, 30, 17, 17, 14, 0, 0],
        'в' => [0, 0, 30, 17, 30, 17, 30, 0, 0],
        'г' => [0, 0, 31, 16, 16, 16, 16, 0, 0],
        'д' => [0, 0, 7, 9, 9, 31, 17, 0, 0],
        'е' => [0, 0, 14, 17, 31, 16, 14, 0, 0],
        'ё' => [10, 0, 14, 17, 31, 16, 14, 0, 0],
        'ж' => [0, 0, 21, 21, 14, 21, 21, 0, 0],
        'з' => [0, 0, 30, 1, 6, 1, 30, 0, 0],
        'и' => [0, 0, 17, 19, 21, 25, 17, 0, 0],
        'й' => [10, 4, 17, 19, 21, 25, 17, 0, 0],
        'к' => [0, 0, 17, 18, 20, 18, 17, 0, 0],
        'л' => [0, 0, 7, 9, 9, 9, 17, 0, 0],
        'м' => [0, 0, 17, 27, 21, 21, 17, 0, 0],
        'н' => [0, 0, 17, 17, 31, 17, 17, 0, 0],
        'о' => [0, 0, 14, 17, 17, 17, 14, 0, 0],
        'п' => [0, 0, 31, 17, 17, 17, 17, 0, 0],
        'р' => [0, 0, 30, 17, 17, 17, 30, 16, 16],
        'с' => [0, 0, 14, 17, 16, 16, 14, 0, 0],
        'т' => [0, 0, 31, 4, 4, 4, 4, 0, 0],
        'у' => [0, 0, 17, 17, 17, 15, 1, 1, 14],
        'ф' => [0, 0, 4, 14, 21, 21, 21, 14, 4],
        'х' => [0, 0, 17, 10, 4, 10, 17, 0, 0],
        'ц' => [0, 0, 18, 18, 18, 18, 31, 1, 0],
        'ч' => [0, 0, 17, 17, 15, 1, 1, 0, 0],
        'ш' => [0, 0, 21, 21, 21, 21, 31, 0, 0],
        'щ' => [0, 0, 21, 21, 21, 31, 1, 0, 0],
        'ъ' => [0, 0, 24, 8, 14, 9, 14, 0, 0],
        'ы' => [0, 0, 17, 17, 29, 21, 29, 0, 0],
        'ь' => [0, 0, 16, 16, 30, 17, 30, 0, 0],
        'э' => [0, 0, 14, 1, 7, 1, 14, 0, 0],
        'ю' => [0, 0, 18, 21, 29, 21, 18, 0, 0],
        'я' => [0, 0, 15, 17, 15, 9, 17, 0, 0],
        _ => return None,
    })
}


// The same five-by-nine cell and Scale2x pass as ASCII. Accents occupy
// the two top rows, cedillas and ogoneks the descender rows.
fn accented(c: char) -> Option<[u8; HEIGHT]> {
    let (base, mark, below) = match c {
        'ß' => return Some([12,18,18,20,18,17,22,16,16]),
        'Ł' => return Some([16,16,18,20,24,16,31,0,0]),
        'ł' => return Some([12,4,6,12,4,4,14,0,0]),
        'ı' => return Some([0,0,12,4,4,4,14,0,0]),
        '°' => return Some([6,9,9,6,0,0,0,0,0]),
        '×' => return Some([0,0,17,10,4,10,17,0,0]),
        '…' => return Some([0,0,0,0,0,0,21,0,0]),
        'À' => ('A', [8,4], false),
        'Á' => ('A', [2,4], false),
        'Â' => ('A', [4,10], false),
        'Ä' => ('A', [10,0], false),
        'Ç' => ('C', [4,8], true),
        'È' => ('E', [8,4], false),
        'É' => ('E', [2,4], false),
        'Í' => ('I', [2,4], false),
        'Õ' => ('O', [9,22], false),
        'Ö' => ('O', [10,0], false),
        'Ü' => ('U', [10,0], false),
        'à' => ('a', [8,4], false),
        'á' => ('a', [2,4], false),
        'â' => ('a', [4,10], false),
        'ã' => ('a', [9,22], false),
        'ä' => ('a', [10,0], false),
        'ç' => ('c', [4,8], true),
        'è' => ('e', [8,4], false),
        'é' => ('e', [2,4], false),
        'ê' => ('e', [4,10], false),
        'ì' => ('i', [8,4], false),
        'í' => ('i', [2,4], false),
        'î' => ('i', [4,10], false),
        'ñ' => ('n', [9,22], false),
        'ò' => ('o', [8,4], false),
        'ó' => ('o', [2,4], false),
        'ô' => ('o', [4,10], false),
        'õ' => ('o', [9,22], false),
        'ö' => ('o', [10,0], false),
        'ù' => ('u', [8,4], false),
        'ú' => ('u', [2,4], false),
        'ü' => ('u', [10,0], false),
        'ą' => ('a', [2,1], true),
        'ć' => ('c', [2,4], false),
        'ę' => ('e', [2,1], true),
        'ğ' => ('g', [10,4], false),
        'İ' => ('I', [4,0], false),
        'ń' => ('n', [2,4], false),
        'Ś' => ('S', [2,4], false),
        'ś' => ('s', [2,4], false),
        'Ş' => ('S', [4,8], true),
        'ş' => ('s', [4,8], true),
        'ź' => ('z', [2,4], false),
        'ż' => ('z', [4,0], false),
        _ => return None,
    };
    let mut bitmap = rows(base);
    if below {
        bitmap[7..].copy_from_slice(&mark);
    } else {
        if base.is_ascii_uppercase() {
            bitmap = match base {
                'A' => [0,0,14,17,31,17,17,0,0],
                'E' => [0,0,31,16,30,16,31,0,0],
                'I' => [0,0,14,4,4,4,14,0,0],
                'O' => [0,0,14,17,17,17,14,0,0],
                'U' => [0,0,17,17,17,17,14,0,0],
                'S' => [0,0,15,16,14,1,30,0,0],
                _ => bitmap,
            };
        }
        bitmap[..2].copy_from_slice(&mark);
    }
    Some(bitmap)
}

#[test]
fn latin_and_cyrillic_use_the_same_pixel_grid() {
    let mut unique = std::collections::HashSet::new();
    for c in ('А'..='я').chain(['Ё','ё']) {
        assert!(unique.insert(rows(c)), "{c}");
        assert_eq!(glyph(c).width, glyph('A').width);
        assert!(glyph(c).alpha.iter().all(|v| matches!(*v,0|255)));
    }
    for c in "ÀÁÂÄÇÈÉÍÕÖÜàáâãäçèéêìíîñòóôõöùúüąćęğİńŚśŞşźżßŁłı".chars() {
        assert!(accented(c).is_some());
        assert_ne!(rows(c),rows(' '));
        assert_eq!(glyph(c).width,glyph('A').width);
    }
    assert_eq!(rows('О'), rows('O'));
}
