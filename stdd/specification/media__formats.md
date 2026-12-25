# Media: Formats (Depends on: media__file.md)

What is it: the formats the player is sure to play.
What isn't it: a limit; a format that is not listed may open too.

| Video | With transparency |
|-------|-------------------|
| H.264, HEVC, AV1, MPEG-1, MPEG-2, MPEG-4, MJPEG, Theora, VC-1, DNxHD | -- |
| VP8, VP9 | in WebM |
| ProRes | 4444 |
| FFV1, QuickTime Animation | yes |

| Audio |
|-------|
| AAC, MP3, Opus, Vorbis, FLAC, ALAC, AC-3, E-AC-3, DTS, WMA, PCM |

| Container |
|-----------|
| MP4, MOV, MKV, WebM, AVI, MPEG-TS, MPEG-PS, FLV, WMV, OGG, WAV, AIFF, M4A |

| Image | With transparency |
|-------|-------------------|
| JPEG, BMP, PNM | -- |
| PNG, APNG, GIF, WebP, TIFF, ICO, QOI, AVIF, HEIC, JPEG XL, SVG, SVGZ | yes |

| Criteria | Test | Status |
|----------|------|--------|
| Every listed video, audio, container and image format plays, with its colors and its tones | tests/media__formats.rs i__every_listed_picture_format_plays - opens a file of every format and looks at its colors<br>tests/media__formats.rs i__every_listed_sound_format_plays - plays a file of every format and counts the waves of its tone<br>tests/media__formats.rs i__colors_are_exact - looks at a gray of the full range<br>tests/media__formats.rs i__large_heic_is_put_together - looks at the tiles of a HEIC | OK |
| In the formats with transparency, what is transparent in the file is transparent in the player | tests/media__formats.rs i__every_listed_picture_format_plays - looks at the pictures over two backgrounds<br>tests/media__formats.rs i__colors_are_exact - looks at colors that are multiplied by their transparency | OK |
| The text of an SVG is drawn with the fonts of the system, a missing font is replaced | tests/media__formats.rs i__svg_shows_text - draws texts in 8 fonts, also in one that is not there | OK |
