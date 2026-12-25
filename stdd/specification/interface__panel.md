# Interface: Panel (Depends on: interface__window.md, media__playback.md, media__folder.md)

What is it: the controls of the open file at the bottom of the window, and when they are visible.
What isn't it: what they control: playing is in media__playback.md, the previous and the next file in media__folder.md.

The panel has only the controls that the open file has a use for:

| Control | Shown for |
|---------|-----------|
| timeline, play/pause, repeat, speed | a file with sound or with more than one picture |
| volume | a file with sound |
| previous, next | every file |

**The controls**

| Criteria | Test | Status |
|----------|------|--------|
| A file has the controls of the table and no other ones | tests/interface__panel.rs i__file_has_only_its_controls - files of each kind | OK |
| The buttons stand in a row from the left edge and the sliders from the right one; a control that is not shown leaves no gap | tests/interface__panel.rs i__controls_stand_in_row_without_gaps - looks where they are<br>tests/interface__panel.rs i__panel_is_52_high_and_as_wide_as_window - windows of several sizes<br>tests/interface__panel.rs i__timeline_and_numbers_are_as_in_mockup - measures them | OK |
| Without a timeline the panel is lower by its height, and the buttons stay as they are and as far from the lower edge of the window | tests/interface__panel.rs i__panel_without_timeline_is_lower - an image and a video in both modes | OK |
| The play/pause button does `player.playToggle` and shows what it would do, the repeat button does `player.repeatToggle`; the first is lit while the file is paused, the second while repeat is on | tests/interface__panel.rs i__buttons_play_pause_and_repeat - clicks them | OK |
| The previous and next buttons do `player.previous` and `player.next`; without such a file the button is dimmed and does nothing | tests/interface__panel.rs i__previous_and_next_open_other_files - clicks them<br>tests/interface__panel.rs i__button_is_dimmed_at_first_and_last_file - both ends of a folder and a change in it | OK |
| The button under the cursor is highlighted, a dimmed one is not | tests/interface__panel.rs i__button_under_cursor_is_highlighted - moves over each | OK |
| While the sound is muted, the volume keeps its number and shows the crossed-out speaker | tests/interface__panel.rs i__muted_sound_keeps_its_volume - mutes and changes the volume | OK |
| The panel looks like the mockup | manual - compare with mockups/panel.svg | -- |

**The sliders: the timeline, the volume and the speed**

| Criteria | Test | Status |
|----------|------|--------|
| Pressing any point of a slider with the left button moves its handle there at once, and what it controls goes along | tests/interface__panel.rs i__press_moves_handle_and_goes_on_as_drag - each slider<br>tests/interface__panel.rs i__sliders_have_their_ranges - both ends of each | OK |
| A press continues as a drag, for as long as the button is held and wherever the cursor is; the release leaves the slider where it is | tests/interface__panel.rs i__press_moves_handle_and_goes_on_as_drag - drags each<br>tests/interface__panel.rs i__drag_goes_anywhere - beyond the window | OK |
| A click seeks once, a press that moves on is a drag of the file | tests/interface__panel.rs i__click_seeks_and_moving_press_drags - looks at every picture on the way<br>tests/interface__panel.rs i__dragged_timeline_holds_file - holds it while it plays | OK |
| A click with the right button on the volume sets it to `defaultVolume`, on the speed to `defaultSpeed` | tests/interface__panel.rs i__config_gives_first_volume_and_speed - clicks each control | OK |
| The player starts with `defaultVolume` and `defaultSpeed` | tests/interface__panel.rs i__config_gives_first_volume_and_speed - starts with values of a config | OK |
| As the window narrows from 608 to 488 pixels, the volume and speed sliders shrink from 120 to 60 pixels; in a narrower one their numbers are not shown | tests/interface__panel.rs i__sliders_shrink_in_narrow_window - windows of several widths | OK |

**The time**

| Criteria | Test | Status |
|----------|------|--------|
| The position and the duration of the file are shown after the buttons; an unknown duration is left out | tests/interface__panel.rs i__time_is_shown_after_buttons - three files at several places<br>tests/interface__panel.rs i__time_is_as_long_as_duration_needs - files of several lengths | OK |
| The timeline has marks at round times: every 1, 5 or 15 seconds, 1, 5 or 15 minutes, 1, 4 or 24 hours, whichever is the smallest that leaves 8 pixels between them; the marks of the next two of these are higher | tests/interface__panel.rs i__timeline_has_marks_at_round_times - files of several lengths | OK |
| While the cursor is over the timeline or drags it, the time at that place is shown above it | tests/interface__panel.rs i__time_at_cursor_is_shown_above_timeline - moves over it and drags it | OK |
| When the duration of a file is unknown, the timeline is hatched, shows no played part and does not respond to the cursor, and the panel says "can’t seek" after the position | tests/interface__panel.rs i__timeline_of_unknown_duration_is_hatched - a file without one | OK |
| The time and "can’t seek" are not shown when they would be closer than 24 pixels to the next control | tests/interface__panel.rs i__time_needs_24_pixels - narrows the window | OK |

**The pressed key**

| Criteria | Test | Status |
|----------|------|--------|
| Every action that a key asks for is shown on the panel after the buttons in the place of the time, the key and the action as the config names them: `b: player.backgroundCycle`; all of it in the color `accent` | tests/interface__panel.rs i__pressed_key_is_shown_in_place_of_time - files of each kind, keys of every place<br>tests/interface__panel.rs i__pressed_key_looks_as_in_mockup - measures it | OK |
| It stays for `messageTimeout` and as long as the key is held; the next one takes its place at once; with 0 it is not shown | tests/interface__panel.rs i__pressed_key_stays_for_its_timeout - presses and holds keys | OK |
| When it would be closer than 24 pixels to the next control or to the edge of the window, it is not shown and the time stays | tests/interface__panel.rs i__pressed_key_needs_24_pixels - narrows the window | OK |

**When it is visible**

| Criteria | Test | Status |
|----------|------|--------|
| In the `always` mode the panel is visible and takes a space of its own, it never covers the picture | tests/interface__panel.rs i__always_mode_has_space_of_its_own - the picture ends above it | OK |
| In the `hover` mode the panel lies over the picture and takes no space of its own | tests/interface__panel.rs i__hover_mode_lies_over_picture - the picture is as before | OK |
| In the `hover` mode it appears after the cursor is held for 300 ms over its place, and hides after the cursor has been outside of it for 300 ms | tests/interface__panel.rs i__hover_mode_takes_300_ms - moves in and out | OK |
| In the `hover` mode it stays while a slider is dragged; when the drag ends with the cursor outside, it hides 300 ms later | tests/interface__panel.rs i__hover_mode_stays_while_slider_is_dragged - drags a slider out | OK |
| In the `hover` mode nothing else brings it up | tests/interface__panel.rs i__hover_mode_ignores_everything_else - keys, the wheel and other things | OK |
| In the `toggle` mode the panel lies over the picture as in `hover`, but only `player.panelToggle` shows and hides it, at once; the cursor does neither | tests/interface__panel.rs i__toggle_mode_obeys_only_its_key - the key, the cursor and other files | OK |
| When the player starts in the `toggle` mode, `panelActiveOnStartup` says whether the panel is shown | tests/interface__panel.rs i__config_says_whether_panel_is_there_at_start - both values in each mode | OK |
| When the mode switches to `toggle`, the panel stays as it is, shown or hidden | tests/interface__panel.rs i__switch_to_toggle_mode_leaves_panel - from both other modes | OK |
| In the other modes `player.panelToggle` does nothing | tests/interface__panel.rs i__other_modes_ignore_key_of_toggle_mode - the key in both | OK |
| The player starts in the first mode of `panelModeCycle`, `all.panelModeCycle` switches to the next one, after the last one to the first | tests/interface__panel.rs i__modes_are_those_of_config - lists of one, two and three modes | OK |
