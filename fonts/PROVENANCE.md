# Font provenance

The four fonts `lintel-text` embeds, all under the SIL Open Font License 1.1. Each licence text sits beside the fonts as `OFL-<family>.txt`, and none of the four names a Reserved Font Name in its copyright line. Downloaded 2026-12-03. `cargo nextest run -p lintel-text` (`tests/fonts.rs`) checks every row below against the files: the SHA-256, the licence file, and that the bytes compiled into the crate are these bytes.

Upstream files are used unmodified, so each hash can be checked against the release it names.

| File | Family | Role | Upstream URL | Version | SHA-256 | Licence |
| --- | --- | --- | --- | --- | --- | --- |
| `Inter-Regular.ttf` | Inter | Body text | <https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip>, `extras/ttf/Inter-Regular.ttf` | 4.1 | `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82` | `OFL-Inter.txt` |
| `SpaceGrotesk-Bold.ttf` | Space Grotesk | Headings | <https://github.com/floriankarsten/space-grotesk>, `fonts/ttf/static/SpaceGrotesk-Bold.ttf` | master (latest release 2.0.0) | `7209bbb75fc0f5c546a5f5773b0db74ffc6abf04c2148c1105cace5765a96bdb` | `OFL-SpaceGrotesk.txt` |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono | Code and shortcuts | <https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip>, `fonts/ttf/JetBrainsMono-Regular.ttf` | 2.304 | `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f` | `OFL-JetBrainsMono.txt` |
| `NotoSansArabic-Regular.ttf` | Noto Sans Arabic | Arabic fallback in every stack | <https://github.com/notofonts/notofonts.github.io>, `fonts/NotoSansArabic/hinted/ttf/NotoSansArabic-Regular.ttf` | 2.013 (main at download) | `bdff3e5659d67e67def05b33f749683b9376ae819d65d3dd62ac4640b3aaef48` | `OFL-NotoSansArabic.txt` |

Noto Sans Arabic is a fourth font the owner's font decision did not list (UIK-47). None of the three house fonts has Arabic glyphs, and falling back to a host font would make the goldens depend on the host.

## Size

| File | Bytes | zstd -19 |
| --- | --- | --- |
| `Inter-Regular.ttf` | 411,640 | 170,722 |
| `JetBrainsMono-Regular.ttf` | 273,900 | 114,118 |
| `NotoSansArabic-Regular.ttf` | 234,892 | 87,172 |
| `SpaceGrotesk-Bold.ttf` | 116,056 | 50,142 |
| Total | 1,036,488 | 422,154 |

Embedded with `include_bytes!`, so the binary grows by the first column.

## Subsetting

Not done: the files are upstream bytes so their hashes can be checked. The OFL allows modified versions, and with no Reserved Font Name the subset may keep its family name, so subsetting is licence-clean as long as the licence text and copyright travel with it. Measured with fontTools `pyftsubset`, all layout features kept:

| Subset | Bytes | Saves |
| --- | --- | --- |
| Noto Sans Arabic, Arabic blocks and presentation forms, hinting kept | 201,596 | 33,296 |
| Noto Sans Arabic, same, hinting dropped | 112,868 | 122,024 |
| Noto Sans Arabic, core Arabic only, hinting dropped | 101,304 | 133,588 |
| Inter, Latin, Latin-1, Latin Extended-A, punctuation, arrows | 128,028 | 283,612 |
| JetBrains Mono, same ranges | 111,304 | 162,596 |

The renderer draws unhinted outlines, so dropping hinting loses nothing on screen. Cutting Inter to Latin drops Cyrillic, Greek and Vietnamese, which is a language-coverage decision (see `docs/decisions.md`).
