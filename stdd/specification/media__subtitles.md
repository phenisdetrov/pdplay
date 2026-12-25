# Media: Subtitles (Depends on: media__file.md, base__terminal.md)

What is it: which subtitles the player reads, and what an entry of them has: when it is there and its text.
What isn't it: how they look and where they stand (interface__subtitles.md). Subtitles that are drawn or styled, such as ASS and the pictures of DVD and Blu-ray, are not read. A file that lies beside a video is not looked for.

They come from one of two places:

- files with subtitles that are given at launch: `pdplay play PATH subtitle PATH PATH`. They are SRT, whatever their name;
- a track of the open file itself: SRT in Matroska, text in MP4.

| Criteria | Test | Status |
|----------|------|--------|
| An entry of an SRT begins with its time, `00:01:02,500 --> 00:01:04,000`, and goes on to the next one; the number before the time does not belong to it. Everything around that may be sloppy: a point for the comma, fewer digits, missing numbers and empty lines, any line ends, an order that is not that of time | tests/media__subtitles.rs i__entries_of_srt_are_read - a tidy one and 13 sloppy ones | OK |
| Italic, bold and underlined text is known as such by the tags `<i>`, `<b>` and `<u>`, also over several lines; `<font>`, `<s>` and what stands in `{\ }` are left out, any other text stays as it is | tests/media__subtitles.rs i__tags_give_text_its_look - tags of all kinds and what only looks like one | OK |
| An SRT may be in UTF-8, UTF-16 of both kinds or Windows-1251 | tests/media__subtitles.rs i__srt_is_read_in_each_encoding - the same text in five kinds of bytes | OK |
| When a file given as subtitles is missing, is not a regular file, is larger than 16777216 bytes or has no entry with a time in it, the player does not start and writes that to the terminal; an open player goes on as it was | tests/media__subtitles.rs i__what_is_no_srt_is_refused - each kind of wrong file<br>tests/base__terminal.rs i__wrong_subtitles_stop_start - launches with them while a player is open | OK |
| Of the tracks in a file that can be shown, it is the one that the file marks as the default one, else the first | tests/media__subtitles.rs i__track_is_default_one_or_first - several tracks with and without a default one | OK |
| When subtitles are given at launch, the track of the file itself is left out | tests/interface__subtitles.rs i__given_files_are_shown_at_once - a video with a track of its own | OK |
| The text of an MP4 has its italic, bold and underlined parts | tests/media__subtitles.rs i__text_of_mp4_has_its_look - compares it with the SRT it was made of | OK |
| The track of a file is read while the file plays, first from the current position on, wherever that goes, and in the end all of it; the file opens and plays as fast as without it | tests/media__subtitles.rs i__track_is_read_from_position_on - what is read next, and that all of it is there at the end<br>tests/interface__subtitles.rs i__entries_are_shown_in_their_time - goes to places in every order | OK |
| A file that is damaged in the middle has the entries up to there | tests/media__subtitles.rs i__damaged_file_has_entries_up_to_damage - half of a file | OK |
