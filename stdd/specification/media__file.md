# Media: File (Depends on: --)

What is it: what becomes of the path the player is given: a file that plays, or a failure that is told.
What isn't it: playing what is in the file (media__playback.md), choosing it (media__folder.md). It opens no second file: no playlists, nothing that a file refers to.

A file is up to two streams that are played together: pictures and sound. An image is a file of one picture, an animated image one of several. The streams decide what the player can do with a file, its format does not.

A cover is an image inside a sound file. It is not a stream: it has no time.

| Criteria | Test | Status |
|----------|------|--------|
| What a file is, its content says, whatever its name and extension are | tests/media__file.rs i__content_says_what_file_is - opens videos, sounds, images and drawings under names of something else | OK |
| The path is taken as it is, no part of its name has a meaning | tests/media__file.rs i__name_has_no_meaning - opens `12:30.mp4`, `file:a.mp4`, `%03d.png` and `a*[b]?.mp4` | OK |
| Nothing outside of the file is opened, whatever is written in it | tests/media__file.rs i__playlist_opens_no_other_file - opens playlists that name a video<br>tests/media__formats.rs i__svg_loads_nothing_from_outside - draws an SVG that names files and an address, and waits for a visit there | OK |
| A path that is not a regular file fails to open, and does not hold the player up | tests/media__file.rs i__only_regular_files_open - opens a pipe, a socket, a folder and an endless device | OK |
| A failure names the function that failed and everything it returned | tests/media__file.rs i__failure_names_function_and_what_it_returned - opens a video without its index, a missing file and a damaged image | OK |
| A file of which nothing can be played fails, and one that breaks while it plays fails there | tests/media__file.rs i__video_without_pictures_fails - plays a video whose data are overwritten<br>tests/media__playback.rs i__file_plays_up_to_where_it_fails - plays files that cannot be read or crash from some moment on<br>tests/media__playback.rs i__stream_that_fails_does_not_stop_the_other - plays a video whose sound cannot be read | OK |
| A damaged file can fail but not stop or crash the player | tests/media__file.rs i__crash_of_decoder_is_a_failure - opens an image on which its decoder crashes<br>tests/media__file.rs i__small_file_takes_no_gigabytes - opens small files that ask for gigabytes, in programs that may take 3 GB<br>tests/media__file.rs i__sound_of_any_rate_ends - plays sound of 1 to 2 billion samples a second | OK |
| A damaged part in the middle of a file is skipped, and the file plays on | tests/media__file.rs i__damaged_part_is_skipped - plays files in 7 formats with zeros or noise in the middle | OK |
| An image that would take more than 1 GB of memory fails, whatever the size of its file | tests/media__file.rs i__image_of_more_than_1_gb_fails - opens images of 16385x16384 in 7 formats, and one of 13500x13500 | OK |
| An SVG that would take more than 30 seconds to draw because of its filters fails | tests/media__file.rs i__svg_with_endless_filter_fails - opens drawings with 6 endless filters and with 3 usual ones | OK |
| A picture that is larger than the graphics card takes fails, and the failure names both sizes | tests/interface__window.rs i__failed_file_shows_error_screen - opens an image of 40000x8 | OK |
| The duration is how long the pictures and the sound of the file last, whatever time their first one has and however long the rest goes on | tests/media__file.rs i__duration_is_that_of_what_plays - plays files in 7 formats whose times start at 5 s or whose subtitles go on<br>tests/media__file.rs i__one_picture_without_sound_is_a_still - opens files with one picture and with several | OK |
| A duration that the file does not tell is unknown | tests/media__file.rs i__duration_is_that_of_what_plays - opens videos without a duration | OK |
| A picture of an animated image whose file gives it no duration, or a duration of 0, is shown for 0.1 seconds | tests/media__file.rs i__picture_without_duration_is_shown_for_100_ms - reads animations in 4 formats without durations | OK |
| A file in which the time starts over in the middle, such as two recordings joined into one, is one file from its beginning to its end | tests/media__file.rs i__time_that_starts_over_plays_as_one_file - plays 17 files joined from several recordings | OK |
| Its parts need not have the same in them: where one has no pictures the last picture before it stays, where one has no sound it is silent | tests/media__file.rs i__parts_need_not_have_the_same - joins recordings with pictures, with sound and with both in 6 orders | OK |
| The pictures are turned and mirrored as the file says | tests/media__file.rs i__picture_is_turned_as_file_says - opens images and videos in 8 formats, each turned in all 8 ways | OK |
| The picture of a sound file is its cover | tests/media__file.rs i__cover_is_picture_of_sound - opens sounds in 7 formats, and covers in 7 image formats | OK |
| Of several covers the one that is marked as the front cover is shown, and when none is marked so, the first | tests/media__file.rs i__front_cover_is_shown - opens sounds with several covers in every order | OK |
| A cover that cannot be read or is too large is left out, and the sound plays as if it had none | tests/media__file.rs i__unusable_cover_is_left_out - opens sounds with damaged covers and one of 30000x30000<br>tests/interface__picture.rs i__cover_too_large_for_card_is_left_out - opens a sound with a cover of 40000x8 | OK |
| A file with a video shows its video, not its cover | tests/media__file.rs i__video_is_shown_instead_of_cover - plays videos with covers in 2 formats | OK |
| An open file plays on when it is renamed, replaced or deleted | tests/media__file.rs i__open_file_does_not_need_its_name - deletes and replaces files that are open | OK |
| A file that is left is read no more, whatever is still being looked for in it | tests/media__file.rs i__stopped_file_is_read_no_more - stops files of which most is missing | OK |
