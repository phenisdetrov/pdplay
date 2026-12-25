# Media: Bitrate (Depends on: media__playback.md)

What is it: how much data the file takes at each place where it was played.
What isn't it: how that is shown (interface__bitrate.md), the bitrate of the whole file (interface__inspector.md).

The bitrate at a place is how many bytes of all the streams of the file together belong to the second before that place.

| Criteria | Test | Status |
|----------|------|--------|
| Every picture has its bitrate, and where the file has no pictures every piece of the sound | tests/media__bitrate.rs i__points_are_seconds_of_file - compares files with what ffprobe says of their packets | OK |
| Only what was played has one: neither a seek nor a drag leaves anything between the places | tests/media__bitrate.rs i__points_are_where_file_was_played - pauses, seeks and drags<br>tests/media__bitrate.rs i__steps_and_repeats_leave_right_points - steps and repeats | OK |
| It is known for the 60 seconds before the position | tests/media__bitrate.rs i__points_reach_60_seconds_back - plays 70 seconds | OK |
