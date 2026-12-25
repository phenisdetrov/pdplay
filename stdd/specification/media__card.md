# Media: Card (Depends on: media__formats.md, media__playback.md)

What is it: decoding of videos on the graphics card.
What isn't it: a difference that can be seen. It only makes large videos cheap to play.

| Criteria | Test | Status |
|----------|------|--------|
| The pictures are the same whether the graphics card or the processor decodes them | tests/media__card.rs i__card_shows_same_pictures_as_processor - compares the screen for 11 formats, while they play, after seeks and at the end<br>tests/media__card.rs i__video_changes_its_size_on_card - the same for a video that changes its size<br>tests/media__card.rs i__place_on_card_may_change_before_it_is_reached - asks for 150 places, each while the one before is on its way<br>tests/media__card.rs i__dragged_video_shows_keyframe_first_on_card - drags, seeks and steps on the card and on the processor | OK |
| Whatever the graphics card cannot decode or stops decoding, the processor decodes, and no picture is missing or shown twice | tests/media__card.rs i__format_card_refuses_plays_on_processor - opens formats that cards do not decode<br>tests/media__card.rs i__failed_card_gives_way_to_processor - the card fails at 5 moments, while it plays and while it is paused<br>tests/media__playback.rs i__failed_decoder_gives_way_without_a_gap - breaks a made-up decoder at 8 places | OK |
| Only videos that are large enough for the card to be faster are decoded on it | tests/media__card.rs i__small_video_is_decoded_on_processor - opens a small and a large video | OK |
| Several videos can be decoded on it at the same time | tests/media__card.rs i__several_videos_play_on_one_card - plays eight at once | OK |
| The player can end at any moment while the card decodes | tests/media__card.rs i__exit_during_decoding_on_card_is_clean - exits while four threads decode | OK |
