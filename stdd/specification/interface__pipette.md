# Interface: Pipette (Depends on: interface__window.md, interface__picture.md)

What is it: finding out the color of a pixel of a video, image or cover.
What isn't it: changing colors, picking them outside the window.

| Criteria | Test | Status |
|----------|------|--------|
| `player.pipetteShow` shows the pipette: a box next to the cursor while the cursor is over the picture, whole inside the window | tests/interface__pipette.rs i__box_is_next_to_cursor_over_picture - moves over the picture and beside it<br>tests/interface__pipette.rs i__box_is_whole_inside_window - at the edges<br>tests/interface__pipette.rs i__pipette_stays_for_next_file - opens other files | OK |
| The box shows 11x11 pixels of the file magnified, at any zoom, the one under the cursor in the middle in a frame, and the color of that one as `RRGGBB` | tests/interface__pipette.rs i__box_shows_pixels_of_file_at_any_zoom - compares them with the file<br>tests/interface__pipette.rs i__color_is_the_one_on_screen - compares it with the screen | OK |
| In transparent parts the pixels are those of the screen, together with the background | tests/interface__pipette.rs i__transparent_pixels_are_shown_with_background - compares them with the screen | OK |
| In a file with an alpha channel the color is `RRGGBBAA`, that of the file without the background | tests/interface__pipette.rs i__color_with_alpha_is_that_of_file - a file with an alpha channel<br>tests/interface__pipette.rs i__only_files_with_alpha_have_eight_digits - files with and without | OK |
| Over a cover it works as over an image | tests/interface__pipette.rs i__pipette_works_over_cover - copies colors of covers, also opens one that fails after a while | OK |
| While a video plays, the box follows its picture | tests/interface__pipette.rs i__box_follows_playing_video - a playing video | OK |
| A click on the picture copies the color and closes the pipette | tests/interface__pipette.rs i__click_copies_color_and_closes_pipette - clicks | OK |
| `pipette.left`, `pipette.down`, `pipette.up` and `pipette.right` move the pipette from where it is to the next pixel of the file, at any zoom; it goes no further than the picture is seen | tests/interface__pipette.rs i__keys_move_pipette_by_pixels - images larger and smaller than the window, zoomed and moved<br>tests/interface__pipette.rs i__pipette_stops_where_picture_ends - every edge of the picture and of the window, and the panel | OK |
| While the keys have moved it, the cursor is hidden, and a cross like it is drawn on the pixel, with the box next to that; as soon as the mouse moves, the pipette is under the cursor again | tests/interface__pipette.rs i__cross_is_drawn_until_mouse_moves - an image and a drawing, moved by keys and then by the mouse | OK |
| `pipette.copy` does the same as a click | tests/interface__pipette.rs i__key_copies_color_and_closes_pipette - after moving it and at once | OK |
| `pipette.playToggle` plays or pauses, and the pipette stays on its pixel | tests/interface__pipette.rs i__file_is_paused_under_pipette - a video, with the pipette under the cursor and moved by keys | OK |
| `pipette.pipetteHide` closes the pipette without copying | tests/interface__pipette.rs i__pipette_hides_without_copying - both keys | OK |
| The pipette looks like the mockup | manual - compare with mockups/pipette.svg | -- |
