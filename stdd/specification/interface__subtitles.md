# Interface: Subtitles (Depends on: interface__window.md, interface__panel.md, interface__actions.md, media__subtitles.md)

What is it: how the subtitles of the open file look, where they stand and how they are moved.
What isn't it: which subtitles there are and what their text is (media__subtitles.md).

Each file with subtitles has a box: as large as its largest entry needs, always the same. It tells where the subtitles stand over each other and where they run into each other and into the edge of the window. It is seen only while it is held with the mouse.

**When they are there**

| Criteria | Test | Status |
|----------|------|--------|
| An entry is on the screen from its beginning up to its end, wherever the position goes; entries at the same time stand below each other | tests/interface__subtitles.rs i__entries_are_shown_in_their_time - while it plays and after seeking | OK |
| `defaultSubtitle` tells whether they are visible at start, `player.subtitleToggle` hides and shows them | tests/interface__subtitles.rs i__subtitles_are_switched_on_and_off - both values, a given file and a track | OK |
| All files that are given at launch are shown at once, each in its own box | tests/interface__subtitles.rs i__given_files_are_shown_at_once - two of them | OK |
| The subtitles given at launch go with their file: another file in the window does not have them | tests/interface__subtitles.rs i__given_files_are_shown_at_once - opens other files afterwards | OK |
| An image has no subtitles; in a file without any the actions for them do nothing | tests/interface__subtitles.rs i__file_without_subtitles_has_no_use_for_their_keys - an image and a video | OK |

**How they look**

| Criteria | Test | Status |
|----------|------|--------|
| The text is white; italic, bold and underlined parts are drawn so | tests/interface__subtitles.rs i__parts_of_text_have_their_look - compares the same words<br>tests/interface__subtitles.rs i__background_lies_only_under_lines - looks for the white | OK |
| Under each line lies the background of `subtitleBackgroundColor`, as wide as that line and a little more, and nowhere else; the backgrounds of lines below each other neither overlap nor leave a gap | tests/interface__subtitles.rs i__background_lies_only_under_lines - two lines of different length | OK |
| `player.subtitleBackgroundColorCycle` goes on to the next color, after the last one to the first | tests/interface__subtitles.rs i__background_lies_only_under_lines - all colors of the default list | OK |
| The text is 4.5 % of the height of the window high, times the scale | tests/interface__subtitles.rs i__size_follows_height_of_window_and_scale - three windows | OK |
| `player.subtitleScaleCycle` goes on to the next scale of `subtitleScale`, after the last one to the first | tests/interface__subtitles.rs i__size_follows_height_of_window_and_scale - two lists | OK |
| A line that would be wider than 80 % of the window goes on in the next one, between words where that is possible | tests/interface__subtitles.rs i__long_line_goes_on_in_next_one - words, a single long one, text without spaces | OK |
| The subtitles look like the mockup | manual - compare with mockups/subtitles.svg | -- |

**Where they stand**

| Criteria | Test | Status |
|----------|------|--------|
| They stand at the bottom in the middle, the text at the lower edge of the box, those of several files over each other, the first one lowest | tests/interface__subtitles.rs i__files_stand_over_each_other - one file and three | OK |
| While the panel is visible they stand above it | tests/interface__subtitles.rs i__usual_place_is_above_panel - all modes of the panel | OK |
| Pressing the left button on a text and moving the mouse moves its box, up to the edges of the window and to the other boxes, and past those to where there is room again; one that is moved stays there when the panel comes | tests/interface__subtitles.rs i__text_is_moved_with_mouse - also far outside of the window<br>tests/interface__subtitles.rs i__usual_place_is_above_panel - shows the panel afterwards | OK |
| While a box is held, its edge is drawn as a line of the color `accent` of the theme, 2 wide, also while it has no text | tests/interface__subtitles.rs i__held_box_has_outline - a press, a movement and a release in two themes | -- |
| No two boxes lie over each other, also when the panel comes, the scale changes or the window gets another size: those that were moved stay where they are if they can, those at their usual place stand above what is in their way, or else in the nearest place that is free. Only when the window has no place for all of them this does not hold | tests/interface__subtitles.rs i__boxes_do_not_overlap - pulls one of three over the others, then changes the panel, the scale and the window<br>tests/interface__subtitles.rs i__box_goes_past_others - pulls one along and across another | -- |
| A press without a movement moves nothing; the wheel and the other buttons work as on the picture below, and so does the left button while the pipette is shown | tests/interface__subtitles.rs i__other_buttons_go_to_picture_below - a click, the wheel, the middle button and the pipette | OK |
| The place is a part of the window: in a window of another size it is the same part, still inside the window | tests/interface__subtitles.rs i__place_is_part_of_window - larger and smaller windows | OK |
| `player.subtitlePlaceReset` brings all of them back to their usual places | tests/interface__subtitles.rs i__key_brings_subtitles_back - moves two of them first | OK |
| The next file in the window finds visibility, scale, background and places as they were | tests/interface__subtitles.rs i__next_file_finds_subtitles_as_they_were - also with an image in between | OK |
