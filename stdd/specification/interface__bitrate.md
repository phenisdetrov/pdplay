# Interface: Bitrate (Depends on: interface__window.md, interface__panel.md, media__bitrate.md)

What is it: the strip that shows how much data the file takes while it plays.
What isn't it: what the bitrate of a place is (media__bitrate.md), the bitrate of the whole file (interface__inspector.md).

| Criteria | Test | Status |
|----------|------|--------|
| `player.bitrateGraphToggle` shows and hides the bitrate, a strip at the top of the window and as wide as it, for a file that has a timeline | tests/interface__bitrate.rs i__strip_shows_and_hides - keys<br>tests/interface__bitrate.rs i__only_files_with_timeline_have_strip - files of each kind<br>tests/interface__bitrate.rs i__inspector_begins_below_strip - together with the inspector | OK |
| The strip has one graph as wide as the window; its unit is that of `bitrateUnit` with the prefix that suits the top of its scale: Kbit/s, Mbit/s, Gbit/s or KB/s, MB/s, GB/s, powers of 1000 | tests/interface__bitrate.rs i__line_and_grid_are_in_their_places - looks at both units<br>tests/interface__bitrate.rs i__unit_suits_scale - bitrates of every size | OK |
| The graph is the 60 seconds of the timeline before the current position: a line where the file was played, whether the strip was shown then or not, and nothing where it was not | tests/interface__bitrate.rs i__graph_is_piece_of_timeline - plays, seeks and pauses<br>tests/interface__bitrate.rs i__graph_starts_over_for_next_file - opens another file<br>tests/interface__bitrate.rs i__moving_graph_looks_like_new_one - compares every frame with a strip drawn anew | OK |
| The graph has marks every 10 seconds and says the current, the average and the highest bitrate of these seconds, all in its unit | tests/interface__bitrate.rs i__line_and_grid_are_in_their_places - looks at the marks<br>tests/interface__bitrate.rs i__values_are_of_last_60_seconds - counts the values | OK |
| The top of the scale is the first round number at or above the highest point of the graph; when that changes, the scale changes smoothly within 200 ms | tests/interface__bitrate.rs i__scale_follows_highest_point - a bitrate that rises and falls | OK |
| The strip looks like the mockup | manual - compare with mockups/bitrate.svg | -- |
