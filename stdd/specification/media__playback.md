# Media: Playback (Depends on: media__file.md)

What is it: how an open file plays: its position, and what is seen and heard there.
What isn't it: the keys and the controls that call for it (interface__actions.md, interface__panel.md).

The position is a time in the file, from 0 to its duration. The picture that is seen and the sound that is heard are always those of the position. Everything below is about how the position moves.

An image has no position: it is one picture that stays.

**Playing**

| Criteria | Test | Status |
|----------|------|--------|
| An open file plays at once, and always from its beginning | tests/media__playback.rs i__open_file_plays_from_beginning - plays files of 5 kinds to their end | OK |
| Pictures and sound keep together, also when the sound card is slower or faster than the clock | tests/media__playback.rs i__picture_follows_sound_card - plays with sound cards that are a tenth slower and faster than the clock | OK |
| Where the file has no sound there is silence of the same length: before the sound starts, in a gap, after its end | tests/media__playback.rs i__gap_in_sound_stays_a_gap - plays videos whose sound starts late or has a gap, at two speeds<br>tests/media__playback.rs i__stream_that_ends_early_does_not_stop_the_other - plays a minute of pictures with a second of sound | OK |
| Where the file has no picture the last one stays, up to the end of the file | tests/media__playback.rs i__last_picture_stays_until_sound_ends - plays videos in 8 containers whose sound goes on<br>tests/media__playback.rs i__stream_that_ends_early_does_not_stop_the_other - plays a minute of sound with a second of pictures<br>tests/media__playback.rs i__gap_in_pictures_keeps_last_one - plays a video with a gap of 7 seconds | OK |
| A video that takes longer to decode than to play leaves pictures out and keeps up with its sound | tests/media__playback.rs i__slow_video_catches_up_with_time - plays a video that decodes two times slower than it plays | OK |
| A cover does not delay the sound | tests/media__playback.rs i__cover_does_not_delay_sound - plays a sound whose cover takes long to decode | OK |
| A sound file with a cover plays, seeks and steps as one without | tests/media__playback.rs i__sound_plays_alike_with_cover - does the same with both | OK |
| Without a sound device the file plays unheard, and it is heard again as soon as there is one | tests/media__playback.rs i__sound_comes_back_with_its_card - takes the sound card away and gives another one | OK |
| The player keeps only what it soon needs, however unevenly the file is laid out and however long it is dragged or stepped through | tests/media__playback.rs i__reads_only_what_is_soon_needed - counts what is read of a video, also when its sound is over<br>tests/media__playback.rs i__shown_pictures_do_not_fill_memory - counts the large pictures that are kept in a drag and in steps<br>tests/media__playback.rs i__long_animation_takes_little_memory - goes to the end of a GIF of 300 frames and steps back, in a program of its own | OK |

**Pausing and seeking**

| Criteria | Test | Status |
|----------|------|--------|
| A paused file keeps its position, its picture and its silence, and goes on from there | tests/media__playback.rs i__paused_file_goes_on_from_there - pauses for a second and goes on | OK |
| A seek goes to exactly the picture and the sound of its place; the picture before stays until then | tests/media__playback.rs i__every_place_has_its_picture - compares places in 20 videos with what is decoded from the beginning<br>tests/media__playback.rs i__place_may_change_before_it_is_reached - asks for 200 places of each video in a hurry<br>tests/media__playback.rs i__seek_decodes_only_what_it_needs - counts what is decoded on the way<br>tests/media__playback.rs i__near_seek_goes_on_from_the_last_one - seeks twice close to each other<br>tests/media__playback.rs i__far_place_is_not_decoded_up_to - asks what is on the way in 4 formats, before and after a keyframe<br>tests/media__playback.rs i__search_does_not_hold_up_seek - seeks while a slow disk is searched | OK |
| A seek stops at the beginning and at the end of the file | tests/media__playback.rs i__seek_keeps_playing_or_pause - seeks before the beginning and after the end | OK |
| A file that played goes on from the new place, a paused one stays paused there | tests/media__playback.rs i__seek_keeps_playing_or_pause - seeks while playing and while paused | OK |
| A file with an unknown duration does not seek | tests/media__playback.rs i__file_without_duration_does_not_seek - seeks and drags a file without a duration | OK |

**Dragging: the position follows the hand until it lets go**

| Criteria | Test | Status |
|----------|------|--------|
| While it is dragged, the file does not play on and makes no sound | tests/media__playback.rs i__held_file_stands_still - holds the position for a second | OK |
| The nearest picture before the place that can be shown at once is shown first, and the exact one as soon as it is decoded | tests/media__playback.rs i__dragged_file_shows_keyframe_first - watches all pictures of a slow video while it is dragged<br>tests/media__playback.rs i__only_dragged_file_shows_keyframes - watches them during seeks and steps | OK |
| A drag without a stop shows pictures on its way, also of a video that is slow to decode | tests/media__playback.rs i__dragged_file_shows_pictures_on_the_way - drags a slow video forward and back without a stop | OK |
| When it is let go, a file that played goes on from there and a paused one stays paused | tests/media__playback.rs i__held_file_stands_still - lets go of a file that played and of a paused one | OK |

**Frame by frame**

| Criteria | Test | Status |
|----------|------|--------|
| A step pauses and moves by exactly one picture of the file, whatever the speed is, and makes no sound | tests/media__playback.rs i__steps_show_every_picture_in_turn - steps through 4 files at 3 speeds | OK |
| Steps stop at the first and at the last picture | tests/media__playback.rs i__steps_stop_at_first_and_last_picture - steps past both ends | OK |
| Steps that come faster than they can be shown do not pile up | tests/media__playback.rs i__steps_do_not_pile_up - steps 1000 times through a slow video | OK |
| Playing goes on from the picture that was stepped to | tests/media__playback.rs i__playing_goes_on_from_stepped_picture - plays after steps and looks for the picture at which the tone starts | OK |
| A file with an unknown duration only steps forward | tests/media__playback.rs i__steps_show_every_picture_in_turn - steps in a file without a duration | OK |

**The end**

| Criteria | Test | Status |
|----------|------|--------|
| A file that has ended stays at its last moment | tests/media__playback.rs i__ended_file_starts_over_when_played - leaves 6 files alone after their end | OK |
| Playing a file that is at its end starts it over from the beginning | tests/media__playback.rs i__ended_file_starts_over_when_played - plays them again | OK |
| With repeat on, the file starts over from the beginning when it ends | tests/media__playback.rs i__ended_file_starts_over_when_played - repeats them three times | OK |

**Volume and speed**

| Criteria | Test | Status |
|----------|------|--------|
| The volume goes from 0% to 250%, 100% is the loudness of the file, 0% is silence | tests/media__playback.rs i__volume_is_loudness - listens to a tone at 5 volumes | OK |
| Muting silences the sound and keeps the volume | tests/media__playback.rs i__volume_is_loudness - mutes a tone | OK |
| The speed goes from 25% to 300% in steps of 25% | tests/media__playback.rs i__speed_keeps_pitch - plays at 6 speeds | OK |
| The speed does not change the pitch of the sound | tests/media__playback.rs i__speed_keeps_pitch - counts the waves of a tone at 6 speeds | OK |
| A sound that the sound card has no place for, such as a tone above its range, is left out and not turned into another one | tests/media__playback.rs i__tone_too_high_for_sound_card_is_silent - plays a tone of 30 kHz on a sound card of 48 kHz | OK |
