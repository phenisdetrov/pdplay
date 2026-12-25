# Interface: Window (Depends on: base__config.md, media__file.md)

What is it: the window of the player: which file it holds, and what lies in it over what.
What isn't it: the things in it, each of them has a file of its own.

The window holds one file, or none. From the bottom to the top there lie in it:

| What | When |
|------|------|
| the picture (interface__picture.md) | a file is open that has pictures or a cover |
| the bitrate (interface__bitrate.md) | it is switched on and the file has a timeline |
| the subtitles (interface__subtitles.md) | the file has any, and they are switched on |
| the inspector (interface__inspector.md) | it is switched on |
| the panel (interface__panel.md) | a file is open |
| the no-file or the error screen (interface__screen.md) | no file is given, or it has failed |
| the file tree (interface__tree.md) | it is switched on |
| the pipette (interface__pipette.md) | it is switched on and the file has pictures or a cover |

What the mouse does goes to the topmost of them under the cursor; the bitrate has no use for it and lets it through, and so does a panel that is hidden. A button that is pressed on one of them belongs to it until it is released, wherever the cursor is.

| Criteria | Test | Status |
|----------|------|--------|
| Launching with a path to a file opens it in a window, launching without one opens the window with the no-file screen | tests/interface__window.rs i__launch_opens_file_or_no_file_screen - opens files of each kind and none<br>tests/interface__window.rs i__type_is_recognized_by_content - files under wrong names | OK |
| A file that fails, at once or while it plays, leaves the error screen in the window | tests/interface__window.rs i__failed_file_shows_error_screen - opens what cannot be played<br>tests/interface__window.rs i__file_failing_during_playback_shows_error_screen - reading fails after two seconds<br>tests/interface__window.rs i__crash_of_decoder_shows_error_screen - the decoder crashes | OK |
| A file dropped on the window while a file is open takes its place | tests/interface__window.rs i__file_dropped_on_open_file_replaces_it - drops one, a broken one and two | OK |
| On the no-file and error screens a file is dropped on the field; beside the field nothing happens | tests/interface__window.rs i__file_dropped_on_field_of_screen_plays - drops beside the field and on it | OK |
| When a file starts opening, the one before it closes at once; until the new one is open the window shows the background and keeps answering | tests/interface__window.rs i__window_answers_while_file_opens - files that open when they are let in<br>tests/interface__window.rs i__left_file_is_read_no_more - leaves files of which most is missing | OK |
| When several files are opened one after another, the last one is played, in whatever order they become ready | tests/interface__window.rs i__window_answers_while_file_opens - lets the last one in first | OK |
| With `secondLaunch` set to `replace`, launching with another file opens it in the window that is open, in the newest one when there are several, and nothing else happens | tests/interface__window.rs i__second_launch_replaces_file - launches again in many ways<br>tests/interface__window.rs i__newest_player_gets_file - several players, also dead ones | OK |
| With `secondLaunch` set to `instance`, launching with another file opens it in its own window | tests/base__terminal.rs i__play_launches_with_file - goes on to a window of its own | OK |
| The next file in the window finds the volume, muting, the speed, repeat, the panel mode, the theme, the background, the bitrate, the inspector and the pipette as they were | tests/interface__window.rs i__next_file_finds_everything_as_it_was - changes everything, then opens others | OK |
| A press belongs to what it was made on until its release | tests/interface__window.rs i__press_belongs_to_what_it_was_made_on - presses on one thing and moves over the others | OK |
| What the mouse does goes to the topmost thing under the cursor | tests/interface__window.rs i__topmost_gets_the_mouse - the wheel and the middle button over each thing | OK |
| The window is drawn again when something in it has changed, and only then | tests/interface__window.rs i__window_is_drawn_only_when_it_changes - counts how often it is drawn<br>tests/interface__window.rs i__end_of_file_is_always_drawn - the end comes at any moment of drawing | OK |
| The cursor is seen while it moves and for 1 second after that | tests/interface__window.rs i__cursor_hides_1_second_after_moving - moves it over everything and waits | OK |
| Closing the window quits the player | tests/interface__actions.rs i__screen_and_quitting_are_on_their_default_keys - the window is gone | OK |
