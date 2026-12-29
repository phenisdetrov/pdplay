# Interface: OSD (Depends on: interface__window.md, interface__actions.md, interface__pipette.md, interface__bitrate.md)

What is it: a box over the picture that tells for a moment what a key has done.
What isn't it: which key was pressed, that is on the panel (interface__panel.md).

| What shows it | What it says |
|---------------|--------------|
| `player.playToggle`, `pipette.playToggle`, `player.frameForward`, `player.frameBackward` | the position to a thousandth of a second: `0:45:03.120` |
| `player.seekForward`, `player.seekBackward`, `player.seekForwardSecond`, `player.seekBackwardSecond` | the same and the step in seconds: `0:45:06.120 +3s`, `0:45:03.120 -3s` |
| the same actions when the duration of the file is unknown | `Can’t seek` |
| `player.volumeIncrease`, `player.volumeDecrease` | the volume and the step: `Volume 80 +2`, `Volume 78 -2` |
| `player.volumeReset` | the volume: `Volume 100` |
| `player.speedIncrease`, `player.speedDecrease` | the speed and the step: `x1.25 +0.25`, `x1.00 -0.25` |
| `player.repeatToggle` | `Repeat is ON`, `Repeat is OFF` |
| `player.previous`, `player.next` | the name of the file that opens: `File: film.mkv` |
| `player.backgroundCycle` | the background as the config names it: `Background: chessDark`, `Background: FF8000` |
| `player.pixelateToggle` | `Pixelate is ON`, `Pixelate is OFF` |
| `player.subtitleToggle` | `Subtitles are ON`, `Subtitles are OFF` |
| `player.subtitleScaleCycle` | the scale: `Subtitle scale: 150` |
| `player.subtitleBackgroundColorCycle` | the color as the config names it: `Subtitle background: 080808BF` |
| `tree.contentFilterCycle` | the content filter as the config names it: `Filter: onlyVisible` |
| `all.volumeMute` | `Muted`, `Unmuted` |
| `all.panelModeCycle` | the panel mode: `Panel: hover` |
| `all.themeCycle` | the name of the theme: `Theme: dark` |
| the click of the pipette, `pipette.copy` | the copied color: `Copied FF8000` |

**What it says**

| Criteria | Test | Status |
|----------|------|--------|
| What the table lists shows the OSD, other actions do not | tests/interface__osd.rs i__osd_says_what_key_has_done - every action over a file<br>tests/interface__osd.rs i__osd_says_what_changes_everywhere - in the file tree, on the error screen and with the pipette | OK |
| The buttons and sliders of the panel and the wheel do not show it | tests/interface__osd.rs i__mouse_shows_no_osd - uses each of them | OK |
| An action that does nothing does not show it; at the end of its range one still does | tests/interface__osd.rs i__action_without_use_shows_no_osd - files of each kind, a step of 0, lists of one value, the only file of a folder<br>tests/interface__osd.rs i__osd_is_shown_at_end_of_range - the position, the volume and the speed | OK |
| The time is the one that the seek or the step goes to, also while the key is held; as on the panel, it is as long as the duration needs | tests/interface__osd.rs i__time_is_the_one_that_key_goes_to - seeks and steps while playing and paused<br>tests/interface__osd.rs i__time_follows_step_that_waits - a step whose picture is not there yet | OK |

**When it is visible**

| Criteria | Test | Status |
|----------|------|--------|
| It appears at once and goes `osdTimeout` after the last press or repeat of a key that shows it; the next one takes its place at once; with 0 it is not shown | tests/interface__osd.rs i__osd_stays_for_its_timeout - several timeouts | OK |
| For 30 ms after each press and each repeat of a held key its box has the color `raised`, then at once the usual one, `surface`; the text does not change | tests/interface__osd.rs i__osd_flashes_with_every_press - presses and holds a key | OK |

**How it looks**

| Criteria | Test | Status |
|----------|------|--------|
| It stands 20 pixels from the left and the upper edge of the window, or below the bitrate while that is shown, over everything else and whether or not the panel is visible | tests/interface__osd.rs i__osd_stands_in_upper_left_corner - with and without what else there is | OK |
| A text that does not fit is cut in the middle with "…", so that at least 20 pixels are left between the box and the right edge of the window | tests/interface__osd.rs i__long_text_is_cut_in_middle - a file with a long name | OK |
| The OSD looks like the mockup | manual - compare with mockups/osd.svg | -- |
