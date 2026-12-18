# Overlay languages for VODKA 0.7.7

Open F10, choose Picture, then Language. Press Enter, use Left or Right and confirm with Enter. Auto uses the Windows UI language. A saved choice goes in the picture section of settings.ini. LARP_LANGUAGE overrides the choice. LARP_GAME_LANGUAGE remains independent.

## Scope

This extension builds on [CUWF's #3875](https://github.com/skuza-oss/vodka/pull/3875) at 5cb3ec5. The base already provides language selection and shared column widths.

### Sources and licensing

[CUWF identified](https://github.com/skuza-oss/vodka/pull/3875#issuecomment-7841540605) https://git.larpcity.xyz/larpcity/larp.git at revision aa41b84cf318b7228f52b4afb987dc0d8dfa71b8 as the GPL-3.0-or-later source for i18n.rs, build.rs, placeholders.rs and the nine base catalogs (de, es, fr, it, pl, pt-BR, ru, tr, zh-TW). CUWF reported no separate translation terms. The English and Simplified Chinese catalogs were modified in #3875. This extension further edits all 11 catalogs.

Chinese labels and glyph rendering draw on [VGLALALA's #1641](https://github.com/skuza-oss/vodka/pull/1641) and [vodka-rdna #77](https://github.com/VGLALALA/vodka-rdna/pull/77).

**[ikurta92-png](https://github.com/ikurta92-png)** contributed the [Russian overlay and runtime feedback](https://github.com/skuza-oss/vodka/pull/3568) at 52b7ecd. In the [11-language extension](https://github.com/CUWF/vodka/pull/1), ikurta92-png connected F9 metrics, compilation progress, performance alerts and F10 status messages (including frame generation) to the language selector. This work also covers Cyrillic and accented Latin pixel glyphs, integration of the Chinese bitmap subset and tests for catalog text fitting the overlay. OpenAI Codex assisted with implementation.

CUWF [adapted the shared column-width calculation and boundary tests](https://github.com/skuza-oss/vodka/pull/3875#issuecomment-7841540605) from [ikurta92-png's original fix](https://github.com/ikurta92-png/vodka/commit/3237b53) in 5cb3ec5.

The 11 catalogs serve F10, startup progress, common F9 metrics and alert text. Russian retains additional runtime feedback. Driver replies and some diagnostic text can still appear in English. The launcher, game dialogue, subtitles and external mods have separate language settings. Native speaker review is welcome.

## Review checklist

- Run cargo test --locked -p larp-core --lib i18n and cargo test --locked -p larp-hle --test overlay_language.
- Switch between English, Russian, Simplified Chinese and Traditional Chinese. Check the first and last item of each F10 tab, F9 in both modes, compilation progress and frame generation feedback.
- Verify bracket spacing, long descriptions and right-aligned metrics at small resolutions. Check the saved choice after a restart and confirm that gameplay language is unchanged.
- Verify catalog provenance with the contributors before redistribution. Keep keys, placeholders and internal setting values stable across locales.

## Pixel fonts

Latin and Cyrillic use the overlay bitmap grid. Chinese menu text uses a subset of [GNU Unifont 16.0.04](https://unifoundry.com/pub/unifont/unifont-16.0.04/font-builds/unifont-16.0.04.hex.gz). Keep overlay-cjk-OFL.txt with distributions. External characters can use the Windows fallback.

To regenerate overlay-cjk.bin, run the following Python from the repository root with the linked archive saved as unifont-16.0.04.hex.gz. Run the chinese_catalogs_use_pixel_glyphs test after changing either catalog.

~~~python
import gzip
from pathlib import Path

with gzip.open("unifont-16.0.04.hex.gz", "rt") as source:
    font = dict(line.strip().split(":") for line in source)
chars = {c for tag in ("zh-CN", "zh-TW")
         for c in Path(f"locales/{tag}.json").read_text(encoding="utf8") if not c.isascii()}
data = bytearray()
for c in sorted(chars):
    bits = bytes.fromhex(font[f"{ord(c):04X}"])
    if len(bits) == 16:
        bits = b"".join(bytes([0, row]) for row in bits)
    assert len(bits) == 32 and any(bits)
    data.extend(ord(c).to_bytes(2, "big") + bits)
Path("crates/larp-gpu/src/overlay/overlay-cjk.bin").write_bytes(data)
~~~
