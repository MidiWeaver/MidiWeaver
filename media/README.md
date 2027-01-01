# MidiWeaver media kit

| File | Use |
| --- | --- |
| `midiweaver-logo.svg`, `-1200.png`, `-3000.png` | Logo with the name, sticker style, on any background |
| `midiweaver-logo-black.svg`, `-white.svg` | One colour logo with the name, transparent |
| `midiweaver-icon.svg`, `-512.png`, `-3000.png` | Icon alone, sticker style (avatar, stickers) |
| `midiweaver-icon-small.svg`, `favicon-*.png` | Icon without outline, for 32 px and below |
| `midiweaver-icon-black.svg`, `-white.svg` | One colour icon, transparent |
| `midiweaver-social-preview.png` | 1280 x 640, for Settings > Social preview of the repository |

## Where they are

The logo with the name is where there is room for it, the icon elsewhere.

| Place | Logo with the name | Icon |
| --- | --- | --- |
| Web page | At the top of wide screens, and of the page that asks for the code | At the top of narrower ones (not on a phone), and in the tab |
| Documentation site | Home page | At the top of each page, and in the tab |
| GitHub | README of the project and of `docs/` | |

Two files are copies, to change with the original:

| Copy | Original |
| --- | --- |
| `docs/logo.svg` | `midiweaver-logo.svg` |
| `web/public/icon.svg` | `midiweaver-icon-small.svg` |

`python3 site/test_build.py` checks that they are the same.

## Colours

| Colour | Value |
| --- | --- |
| Light orange | `#ff9c63` |
| Dark orange | `#c2490c` |
| Charcoal | `#1d1d1b` |
| White | `#ffffff` |

The letters are drawn from Barlow Bold (SIL Open Font License), changed for the
logo and converted to paths: no font is needed to show it.

For die-cut stickers, ask the printer to cut along the outer white outline.
