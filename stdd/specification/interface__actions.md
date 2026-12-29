# Interface: Actions (Depends on: base__config.md, interface__keys.md, interface__window.md)

What is it: everything the keyboard can do in the player, who has the keyboard, and which keys do it.
What isn't it: what the mouse does.

The name of an action starts with its place. The keyboard belongs to one place at a time, the first of these that is there:

| Place | Has the keyboard |
|-------|------------------|
| `question` | while the file tree asks a question |
| `rename` | while keys type into the name of an item of the file tree |
| `filter` | while keys type into the filter of the file tree |
| `tree` | while the file tree is shown |
| `error` | on the no-file and error screens |
| `pipette` | while the pipette is shown |
| `inspector` | while the inspector is shown |
| `player` | while a file is open |

The place that has the keyboard has all of it, the actions of the others do not work. Two sets of actions belong to no place: `all` works everywhere but in `rename` and `filter`, where the keys are for typing; there `line` works (interface__line.md).

| Action | What it does | Default keys |
|--------|--------------|--------------|
| `player.treeShow` | shows the file tree | `tab` |
| `player.playToggle` | pauses or resumes | `space` |
| `player.frameForward` | pauses and shows the next frame | `.` |
| `player.frameBackward` | pauses and shows the previous frame | `,` |
| `player.previous` | opens the previous file of the folder | `shift+,` |
| `player.next` | opens the next file of the folder | `shift+.` |
| `player.repeatToggle` | turns repeating on or off | `r` |
| `player.seekForward` | goes forward by `seekStep` | `l` `right` |
| `player.seekBackward` | goes back by `seekStep` | `h` `left` |
| `player.seekForwardSecond` | goes forward by `seekSecondStep` | `shift+l` `shift+right` |
| `player.seekBackwardSecond` | goes back by `seekSecondStep` | `shift+h` `shift+left` |
| `player.speedIncrease` | raises the speed by `speedStep` | `shift+k` `shift+up` |
| `player.speedDecrease` | lowers the speed by `speedStep` | `shift+j` `shift+down` |
| `player.volumeIncrease` | raises the volume by `volumeStep` | `k` `up` |
| `player.volumeDecrease` | lowers the volume by `volumeStep` | `j` `down` |
| `player.volumeReset` | sets the volume to `defaultVolume` | `ctrl+m` |
| `player.backgroundCycle` | switches to the next background, after the last one to the first | `b` |
| `player.pixelateToggle` | shows the pixels of a picture that is made larger as squares, or smooths them again | `x` |
| `player.pipetteShow` | shows the pipette | `c` |
| `player.inspectorShow` | shows the inspector | `i` |
| `player.bitrateGraphToggle` | shows or hides the bitrate | `g` |
| `player.panelToggle` | shows or hides the panel in its `toggle` mode | `p` |
| `player.subtitleToggle` | shows or hides the subtitles | `s` |
| `player.subtitleScaleCycle` | switches to the next scale of `subtitleScale`, after the last one to the first | `shift+s` |
| `player.subtitleBackgroundColorCycle` | switches to the next color of `subtitleBackgroundColor`, after the last one to the first | `ctrl+s` |
| `player.subtitlePlaceReset` | brings the subtitles back to their usual places | `alt+s` |
| `player.quit` | quits the player | `q` |
| `pipette.left` | moves the pipette one pixel to the left | `h` `left` |
| `pipette.down` | moves the pipette one pixel down | `j` `down` |
| `pipette.up` | moves the pipette one pixel up | `k` `up` |
| `pipette.right` | moves the pipette one pixel to the right | `l` `right` |
| `pipette.copy` | copies the color and closes the pipette | `enter` |
| `pipette.playToggle` | plays or pauses, the pipette stays where it is | `space` |
| `pipette.pipetteHide` | closes the pipette without copying | `c` `escape` |
| `inspector.inspectorHide` | hides the inspector | `i` `escape` |
| `tree.treeHide` | hides the file tree | `tab` `escape` |
| `tree.previous` | selects the item above | `k` `up` |
| `tree.next` | selects the item below | `j` `down` |
| `tree.in` | goes into the selected folder | `l` `right` |
| `tree.out` | goes to the folder above | `h` `left` |
| `tree.open` | opens the selected file | `space` `enter` |
| `tree.filterShow` | starts typing into the filter | `f` |
| `tree.filterReset` | resets the filter | `ctrl+f` |
| `tree.contentFilterCycle` | switches to the next content filter of `treeContentFilter`, after the last one to the first | `shift+f` |
| `tree.goTo` | opens the next folder of `gotoPath`, after the last one the first | `g` |
| `tree.trash` | moves the selected item to the trash, after a question | `d` |
| `tree.rename` | starts typing into the name of the selected item | `r` |
| `filter.filterHide` | stops typing into the filter | `enter` `escape` |
| `rename.apply` | gives the item the typed name | `enter` |
| `rename.cancel` | leaves the item its name | `escape` |
| `question.yes` | does what the question asks | `y` `enter` |
| `question.no` | does not do it | `n` `escape` |
| `line.back` | moves the cursor back by a character | `left` |
| `line.forward` | moves the cursor forward by a character | `right` |
| `line.backWord` | moves the cursor back by a small word | `ctrl+left` |
| `line.forwardWord` | moves the cursor forward by a small word | `ctrl+right` |
| `line.backBigWord` | moves the cursor back by a big word | `alt+left` |
| `line.forwardBigWord` | moves the cursor forward by a big word | `alt+right` |
| `line.begin` | moves the cursor to the beginning | `ctrl+q` |
| `line.end` | moves the cursor to the end | `ctrl+e` |
| `line.selectBack` | selects back by a character | `shift+left` |
| `line.selectForward` | selects forward by a character | `shift+right` |
| `line.selectBackWord` | selects back by a small word | `ctrl+shift+left` |
| `line.selectForwardWord` | selects forward by a small word | `ctrl+shift+right` |
| `line.selectBackBigWord` | selects back by a big word | `alt+shift+left` |
| `line.selectForwardBigWord` | selects forward by a big word | `alt+shift+right` |
| `line.selectAll` | selects everything | `ctrl+a` |
| `line.deleteBack` | deletes what is selected, or a character back | `backspace` |
| `line.deleteForward` | deletes what is selected, or a character forward | `shift+backspace` |
| `line.deleteBackWord` | deletes what is selected, or a small word back | `ctrl+backspace` |
| `line.deleteForwardWord` | deletes what is selected, or a small word forward | `ctrl+shift+backspace` |
| `line.deleteBackBigWord` | deletes what is selected, or a big word back | `alt+backspace` |
| `line.deleteForwardBigWord` | deletes what is selected, or a big word forward | `alt+shift+backspace` |
| `line.copy` | copies what is selected | `ctrl+c` |
| `line.cut` | deletes what is selected | `ctrl+x` |
| `line.paste` | puts in the text of the clipboard | `ctrl+v` |
| `line.undo` | takes the last change back | `ctrl+z` |
| `line.redo` | makes it again | `ctrl+shift+z` |
| `error.treeShow` | shows the file tree | `tab` |
| `error.copyReport` | copies the log | `ctrl+c` |
| `all.volumeMute` | mutes the sound or brings it back | `m` |
| `all.panelModeCycle` | switches to the next panel mode of `panelModeCycle`, after the last one to the first | `shift+p` |
| `all.themeCycle` | switches to the next theme of `theme`, after the last one to the first | `t` |
| `all.quit` | quits the player | `ctrl+q` |

| Criteria | Test | Status |
|----------|------|--------|
| Every action does what the table says | tests/interface__actions.rs i__player_is_on_its_default_keys - over a file<br>tests/interface__actions.rs i__screen_and_quitting_are_on_their_default_keys - on the error screen, and quitting<br>tests/interface__actions.rs i__tree_is_on_its_default_keys - in the file tree<br>tests/interface__actions.rs i__line_is_on_its_default_keys - in a line<br>tests/interface__actions.rs i__seeking_stops_at_beginning_and_end - at both ends of a file<br>tests/interface__actions.rs i__steps_are_those_of_config - steps of several sizes | OK |
| Without a config, every action is on its default keys | tests/interface__actions.rs i__player_is_on_its_default_keys - over a file<br>tests/interface__actions.rs i__screen_and_quitting_are_on_their_default_keys - on the error screen, and quitting<br>tests/interface__actions.rs i__tree_is_on_its_default_keys - in the file tree<br>tests/interface__actions.rs i__line_is_on_its_default_keys - in a line | OK |
| Only the actions of the place that has the keyboard work, and those of `all`, in `rename` and `filter` those of `line` | tests/interface__actions.rs i__only_actions_of_place_with_keyboard_work - every action in every place | OK |
| In `rename` and `filter` every key that is not of an action there types | tests/interface__actions.rs i__keys_type_into_filter_and_name - presses every key there | OK |
| When a combination is bound both in `all` and in the place that has the keyboard, the action of that place works | tests/interface__actions.rs i__binding_of_place_goes_before_all - bound in both | OK |
| `all.volumeMute` works also while no file is open or the open one has no sound; the next file opens muted then | tests/interface__actions.rs i__sound_is_muted_everywhere - mutes in every place | OK |
| `player.volumeReset` leaves muted sound muted | tests/interface__actions.rs i__reset_volume_is_that_of_config - with and without sound | OK |
| With `seekStep` or `seekSecondStep` set to 0 the actions that have this step do nothing | tests/interface__actions.rs i__steps_are_those_of_config - both set to 0 | OK |
| An action that the open file has no use for does nothing | tests/interface__actions.rs i__action_without_use_does_nothing - files of each kind | OK |
| Holding a key repeats seeking, frame steps, volume, speed, moving the pipette and through the file tree, typing and the actions of `line`; the other actions work once per press | tests/interface__actions.rs i__held_key_repeats_only_some_actions - holds the keys | OK |
| A held key does its action `repeatRate` times a second, however often the system repeats it; the pause before the first repeat and typing are those of the system | tests/interface__actions.rs i__held_key_repeats_at_rate_of_config - rates below and above that of the system<br>tests/interface__actions.rs i__typing_repeats_at_rate_of_system - holds a letter<br>tests/interface__actions.rs i__first_repeat_comes_when_system_says - several pauses and none | OK |
| Several held keys repeat at the same time, each for itself; the panel and the OSD tell only of the last pressed one | tests/interface__actions.rs i__held_keys_repeat_together - moves the pipette both ways, seeks and changes the volume | OK |
| The repeating ends when the key is released, something else gets the keyboard or the window loses it | tests/interface__actions.rs i__repeating_ends_with_key - ends it in each way | OK |
| With `clear` set to `false`, a listed action has the listed keys instead of its default ones, and the other actions keep theirs, except the keys that are listed | tests/interface__actions.rs i__listed_bindings_are_added_to_default_ones - a list of bindings | OK |
| With `clear` set to `true`, only the listed bindings work | tests/interface__actions.rs i__clear_leaves_only_listed_bindings - the same list | OK |
| An action bound to `null` has no keys | tests/interface__actions.rs i__action_bound_to_null_has_no_keys - one bound to null | OK |
