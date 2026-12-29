# Interface: Picture (Depends on: interface__window.md, media__file.md)

What is it: the video, image or cover of a sound file in the window: how large it is, which part of it is seen, and what is under its transparent parts.
What isn't it: the size of the window.

Its place is the window without the panel, when the panel takes a space of its own.

| Criteria | Test | Status |
|----------|------|--------|
| Until it is zoomed or moved, a picture fills its place: whole, as large as fits, with its proportions kept, also when its pixels are wider than high | tests/interface__picture.rs i__picture_fills_its_place - pictures and windows of many proportions | OK |
| Turning the wheel up over it makes it larger, turning it down makes it smaller, by a tenth for each step | tests/interface__picture.rs i__wheel_zooms_by_a_tenth - whole steps and parts of them | OK |
| The point of the picture under the cursor stays under the cursor while it is zoomed | tests/interface__picture.rs i__point_under_cursor_stays - zooms at several points | OK |
| The zoom goes from 1% to 10000%; at 100% one pixel of the picture takes one pixel of the screen | tests/interface__picture.rs i__zoom_goes_from_1_to_10000_percent - to both ends | OK |
| While the middle mouse button is held, the picture moves with the cursor | tests/interface__picture.rs i__middle_button_moves_picture - drags it | OK |
| Pressing and releasing the middle mouse button without moving the mouse by a single pixel fits the picture into its place again | tests/interface__picture.rs i__middle_click_fits_picture_again - clicks after moving and zooming | OK |
| When its place changes its size, what was in the middle of the place of a zoomed or moved picture stays in the middle, and the zoom stays | tests/interface__picture.rs i__middle_stays_when_place_changes - other sizes of the window and other modes of the panel | OK |
| Another file starts without zoom | tests/interface__picture.rs i__next_file_starts_without_zoom - opens another | OK |
| An SVG is sharp at any size it is shown at | tests/interface__picture.rs i__svg_is_sharp_at_any_size - looks at its edges when zoomed | OK |
| A picture that is made larger is smooth: its colors blend into each other. `player.pixelateToggle` makes each of its pixels a square of one color with sharp edges and the next press makes it smooth again, also for the files that are opened later; at the start of the player it is off | tests/interface__picture.rs i__pixelated_picture_shows_its_pixels_as_squares - compares every pixel of the screen with the file, for images, videos and a giant picture<br>tests/interface__picture.rs i__pixelation_stays_for_next_file - opens others | OK |
| In a picture that is not made larger and in an SVG it changes nothing | tests/interface__picture.rs i__pixelation_changes_only_what_is_made_larger - compares the screen with and without it | OK |
| Under the transparent parts lies the background: the first one of `background` at start, `player.backgroundCycle` switches to the next one, after the last one to the first | tests/interface__picture.rs i__transparent_parts_show_background - every background<br>tests/interface__picture.rs i__checkerboard_moves_with_picture - moves the picture | OK |
| A picture of any size that can be opened is shown, also one that is larger than the graphics card takes: it is as sharp as any other at any zoom, and nothing shows that it is drawn in parts | tests/interface__picture.rs i__giant_picture_is_drawn_like_any_other - compares every pixel of the screen with the file, at many zooms and places, in all turns<br>tests/interface__picture.rs i__giant_transparent_picture_shows_background - the same with transparent parts<br>tests/interface__pipette.rs i__pipette_reads_giant_picture - its colors at several zooms | OK |
| When such a picture is made smaller, a pixel of the screen has the color of all pixels of the file that lie under it, so that nothing flickers | tests/interface__picture.rs i__giant_picture_made_smaller_is_smooth - stripes of a pixel, and a single bright line | OK |
| A cover is shown, zoomed and moved like an image, with the background under its transparent parts | tests/interface__picture.rs i__cover_is_shown_like_image - does the same with a cover and with the image itself | OK |
| The checkerboards look like the mockup | manual - compare with mockups/backgrounds.svg | -- |
