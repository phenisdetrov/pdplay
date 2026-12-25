# Interface: Inspector (Depends on: interface__window.md, media__file.md)

What is it: what the open file consists of and what is written in it.
What isn't it: changing the file.

| Criteria | Test | Status |
|----------|------|--------|
| `player.inspectorShow` shows the inspector, a box over the right side of the picture, `inspector.inspectorHide` hides it | tests/interface__inspector.rs i__inspector_shows_and_hides - keys<br>tests/interface__inspector.rs i__box_fits_its_place - windows of several sizes<br>tests/interface__inspector.rs i__inspector_stays_for_next_file - opens other files | OK |
| It shows the name and the size of the file, its container or image format, and the duration and the bitrate when it has them | tests/interface__inspector.rs i__file_is_named_and_measured - containers and images, with and without a duration<br>tests/interface__inspector.rs i__duration_is_that_of_panel - files with difficult durations | OK |
| For every stream in the file, also those that are not played, it shows the type, the codec with the profile, the bitrate and the language | tests/interface__inspector.rs i__every_stream_is_described - a film with five streams, a sound with a cover | OK |
| For a video stream or an image it also shows the size in pixels, the frame rate, the pixel format and the color space; for a sound stream, the sample rate and the channels | tests/interface__inspector.rs i__every_stream_is_described - videos, images and sounds | OK |
| It shows all EXIF fields and all tags of the file, with the names they have there; for a field with binary data, its size | tests/interface__inspector.rs i__exif_is_shown - the same EXIF in every format, in both byte orders<br>tests/interface__inspector.rs i__damaged_exif_shows_what_is_left - ends it at every length and damages it<br>tests/interface__inspector.rs i__tags_are_shown - tags of a PNG and of a container | OK |
| The bitrates are in the unit of `bitrateUnit` with the prefix that suits each: Kbit/s, Mbit/s, Gbit/s or KB/s, MB/s, GB/s; sizes are always in bytes; both in powers of 1000 | tests/interface__inspector.rs i__bitrates_are_in_unit_of_config - reads them in both units | OK |
| What the file does not say is not shown | tests/interface__inspector.rs i__what_file_does_not_say_is_left_out - files that say little | OK |
| When the inspector is higher than its place, the wheel over it scrolls it | tests/interface__inspector.rs i__wheel_scrolls_inspector - turns the wheel over it | OK |
| The inspector looks like the mockup | manual - compare with mockups/inspector.svg | -- |
