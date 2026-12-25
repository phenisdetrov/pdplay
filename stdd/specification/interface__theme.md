# Interface: Theme (Depends on: base__config.md)

What is it: the colors and the fonts of the interface.
What isn't it: the colors of a video or image and what is under its transparent parts (interface__picture.md).

A theme has a name and all of these colors. `dark` and `light` are there by default:

| Color | Used for | `dark` | `light` |
|-------|----------|--------|---------|
| `background` | the window around the video or image and everything that lies deeper than the rest: the timeline and the tracks of the sliders, the parent folder and the filter in the file tree, the log and the drop field, the strip of the bitrate; text on the color `text` | `111213` | `C6CBCE` |
| `surface` | the panel, the no-file and error screens and the boxes: the file tree, the inspector, the pipette, the time above the timeline | `1C1E20` | `E6E9EA` |
| `raised` | the button or item under the cursor, the open folder in its parent, the names of the groups in the inspector | `2B2F32` | `D3D8DA` |
| `line` | the lines between parts, a dimmed button | `3B3F42` | `B0B7BB` |
| `fill` | the played part of the timeline and its marks, the filled part of the sliders, a button that is switched on, the area of the graph, the frames of the boxes, the icons of files | `4A5055` | `9AA2A7` |
| `dim` | text and icons of less importance | `7F878C` | `626A6F` |
| `text` | text and icons, the handles of the sliders, the line of the graph, the selected item | `DFE3E5` | `1F2326` |
| `accent` | what is now, and nothing else: the position on the timeline and in the graph, the open file in the file tree, the held box of subtitles | `E2503C` | `D23A26` |

| Criteria | Test | Status |
|----------|------|--------|
| Every part of the interface has the colors of the current theme and no other ones; the boxes have black shadows | tests/interface__theme.rs i__every_part_has_color_of_theme - compares every pixel of 16 screens in two themes | OK |
| The player starts with the first theme of `theme`, `all.themeCycle` switches to the next one, after the last one to the first | tests/interface__theme.rs i__theme_cycle_goes_through_themes - goes around twice | OK |
| A list of themes in the config takes the place of the default one | tests/interface__theme.rs i__theme_cycle_goes_through_themes - three themes of its own | OK |
| Everything with letters of equal width is written in `fontMono`, the subtitles and the drop field in `fontSans` | tests/interface__theme.rs i__texts_have_fonts_of_config - changes one of them at a time and looks at what changes | -- |
