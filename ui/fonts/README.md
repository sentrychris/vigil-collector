# Fonts in Vigil's own windows

The compact window and Settings (`ui/compact.slint`, `ui/settings.slint`)
are drawn by the program itself, so the fonts they use are built into the
program rather than loaded by a browser. They are the faces the web
dashboard names for the same jobs:

| Files | Font | Used for |
| --- | --- | --- |
| `Montserrat-500.ttf`, `-600`, `-700` | [Montserrat](https://github.com/JulietaUla/Montserrat) 9.000 | Names, headings and other text: each window's default font |
| `IBMPlexMono-400.ttf`, `-600`, `-700` | [IBM Plex Mono](https://github.com/IBM/plex) 2.3 | Details and table figures (`Type.mono`, `Type.mono-semibold`) |
| `Lato-300.ttf` | [Lato](https://www.latofonts.com) 1.104 | The large readings (`Type.figures`) |

All three are under the SIL Open Font License 1.1, in `OFL.txt` beside
this file with each font's copyright line. The files are as published on
Google Fonts, unchanged apart from their names: one weight each, Latin
only.

The `import` lines at the top of `ui/common.slint` bring them in, and
both windows reach them through it. `build.rs` hands `ui/vigil.slint` to
Slint, which follows the imports and embeds the fonts it finds. The
Windows build carries them; on Linux and macOS, where Vigil has no
windows of its own, only the test builds do, as the tests draw the
windows headless.

The web dashboard does not use these files. It loads Montserrat and Lato
from Google Fonts at runtime and names IBM Plex Mono without loading it
(see [web/BRANDING.md](../../web/BRANDING.md), §4).
