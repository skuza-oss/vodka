# Overlay translations and CJK glyphs

The launcher passes its UI language through `LARP_OVERLAY_LANGUAGE`.
`zh-CN` (also `zh`, `zh_Hans`, or `zh-Hans-CN`) enables Simplified Chinese
for F9, F10, and the pipeline compilation banner. Other languages keep the
original English. Standalone CLI runs can set that variable explicitly;
when it is absent, `LARP_GAME_LANGUAGE` is used as a fallback.

`zh-CN.tsv` contains hand-authored translations keyed by English display
text. Setting names, INI values, environment variable names, paths, numbers,
and game behavior are not localized. Rust-style format fields are matched
only at the display boundary, preserving their names and numeric values.
Unknown diagnostic messages fall back to English. The existing ASCII font
and English word wrapping are retained.

`../zh-font.bin` is the **VODKA CJK UI subset**, a bitmap derivative of
[Noto Sans CJK SC Regular 2.004](https://github.com/notofonts/noto-cjk/blob/main/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf).
Copyright 2014-2021 Adobe. The font subset remains under SIL OFL 1.1; see
[OFL.txt](OFL.txt), also included in release archives as `licenses/Noto-CJK-OFL.txt`.
No Microsoft font data is included.

To reproduce the atlas, install Pillow 13.0.0 and run:

```powershell
python scripts/build-overlay-cjk-font.py path/to/NotoSansCJKsc-Regular.otf
```

The generator checks the source SHA-256:
`2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b`.
It rasterizes every non-ASCII scalar in the translation catalog at 17 px
into 22 × 18 cells. Each sorted record has a little-endian u16 scalar and
18 rows of three-byte bitmasks (56 bytes total). Cargo uses the checked-in
atlas without Python, network access, or an installed CJK font.
