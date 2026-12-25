# Media: Folder (Depends on: media__file.md, base__config.md)

What is it: the items of a folder as the player sees them: which ones, in what order, and which one is next to a file.
What isn't it: moving through them and changing them (interface__tree.md).

| `treeContentFilter` | Items |
|---------------------|-------|
| `all` | everything |
| `onlyVisible` | everything but hidden files and folders |
| `onlyCapable` | the folders and the files that the player can open, without the hidden ones |

| Criteria | Test | Status |
|----------|------|--------|
| In the file tree a folder has the items that `treeContentFilter` says | tests/media__folder.rs i__items_are_those_of_content_filter - reads a folder with everything in it for each value | OK |
| Whether the player can open a file, its content says, as when it is opened | tests/media__folder.rs i__items_are_those_of_content_filter - files under wrong names, broken ones, a program, a page | OK |
| Folders come first, then files, both in alphabetical order without regard to letter case; digits are compared one by one, so `10` comes before `2` | tests/media__folder.rs i__folders_come_first_in_alphabetical_order - names in both cases, with numbers and in Russian | OK |
| What appears, disappears, is renamed or gets another content in the folder does so in its items by itself | tests/media__folder.rs i__items_follow_changes_in_folder - changes both folders in many ways, also 3000 at once | OK |
| The previous and the next file of a file are its neighbours among the files of its folder that the player can open, without the hidden ones, whatever the file tree shows; the first one has no previous one, the last one no next one | tests/media__folder.rs i__neighbours_are_files_that_player_can_open - goes both ways through the folder with each content filter | OK |
| Going to the neighbour several times at once goes that many files on, also while the folder is still being read | tests/media__folder.rs i__neighbours_are_those_of_place - presses the keys several times at once | OK |
| When the file itself is gone from its folder, its neighbours are those of the place where it was | tests/media__folder.rs i__neighbours_are_those_of_place - deletes the open file | OK |
