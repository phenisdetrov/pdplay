# Interface: Tree (Depends on: interface__window.md, interface__actions.md, interface__line.md, media__folder.md)

What is it: the file tree: choosing another file from inside the window, renaming it or moving it to the trash, without going back to the terminal.
What isn't it: which items a folder has (media__folder.md); copying or moving files elsewhere, a library, a queue.

**The folders**

| Criteria | Test | Status |
|----------|------|--------|
| The tree is shown over the picture and the panel, and the file keeps playing under it | tests/interface__tree.rs i__tree_opens_above_picture_and_panel - clicks on what lies under it<br>tests/interface__tree.rs i__file_keeps_playing_under_tree - a folder of 2000 files | OK |
| The right column is the open folder, the left one its parent with the open folder marked | tests/interface__tree.rs i__columns_show_open_folder_and_its_parent - looks at both, also in the root | OK |
| When a file is given, whether it opened or not, the tree opens in the folder of that file each time it is shown | tests/interface__tree.rs i__tree_opens_in_folder_of_file - paths of many kinds | OK |
| When no file is given or the folder of the file does not exist, the tree opens in the directory the player was launched from | tests/interface__tree.rs i__tree_opens_in_working_directory_without_folder - no file and missing folders | OK |
| `tree.in` goes into the selected folder, on a file it does nothing, or opens it with `treeInOpen` set to `true` | tests/interface__tree.rs i__in_opens_file_only_if_told - both values of `treeInOpen` | OK |
| `tree.out` goes to the folder above | tests/interface__tree.rs i__out_selects_folder_it_came_out_of - up to the root | OK |
| `tree.goTo` goes to the first folder of `gotoPath`, and from a folder of `gotoPath` to the one after it, from the last one to the first | tests/interface__tree.rs i__go_to_goes_through_folders - three folders and others | OK |
| When `gotoPath` has no other folder than the open one, `tree.goTo` does nothing | tests/interface__tree.rs i__go_to_goes_through_folders - one folder | OK |
| `tree.open` opens the selected file in the same window in place of the current one, and the tree hides | tests/interface__tree.rs i__open_plays_selected_file_and_hides_tree - a file, a broken one and a folder | OK |

**The content filter**

| Criteria | Test | Status |
|----------|------|--------|
| Both columns have the items that the content filter lets through: the first one of `treeContentFilter` at start, `tree.contentFilterCycle` switches to the next one, after the last one to the first | tests/interface__tree.rs i__content_filter_goes_through_list - lists of one, two and three | OK |
| The content filter stays when the tree hides and when another file is opened | tests/interface__tree.rs i__content_filter_goes_through_list - hides the tree and opens a file | OK |
| Switching the content filter keeps the open folder and what is typed into the filter | tests/interface__tree.rs i__content_filter_goes_through_list - with a filter | OK |

**The selected item**

| Criteria | Test | Status |
|----------|------|--------|
| When the tree is shown, the current file is selected | tests/interface__tree.rs i__current_file_is_selected_at_first - files in the list and not, found in several orders | OK |
| `tree.previous`, `tree.next` and each step of the wheel move the selection by one item, up to the first and the last one | tests/interface__tree.rs i__previous_and_next_move_selection - the keys<br>tests/interface__tree.rs i__wheel_moves_selection - whole steps and parts of them | OK |
| Coming out of a folder selects that folder; going into one selects what was selected there last since the tree was shown | tests/interface__tree.rs i__out_selects_folder_it_came_out_of - goes out of several<br>tests/interface__tree.rs i__in_selects_what_was_selected_last - goes in and out | OK |
| When there is no such item, the first one is selected | tests/interface__tree.rs i__first_item_is_selected_instead_of_missing_one - deletes and filters it | OK |
| When the items change while the tree is shown, also with `tree.contentFilterCycle`, the selection stays on its item; when that one disappears, the one that takes its place is selected, or the last one | tests/interface__tree.rs i__selection_stays_on_its_item - changes the folder in many ways<br>tests/interface__tree.rs i__selection_stays_when_content_filter_changes - an item that stays, goes and comes back | OK |
| A column with more items than it has rows scrolls and keeps the selected item visible | tests/interface__tree.rs i__long_column_scrolls_to_selected_item - goes through 40 items and back | OK |
| A click on an item of the open folder selects it, a click on the selected one opens the file like `tree.open` or goes into the folder like `tree.in` | tests/interface__tree.rs i__click_selects_item - clicks on items and beside them<br>tests/interface__tree.rs i__click_on_selected_item_opens_it - a folder and a file | OK |

**The filter**

| Criteria | Test | Status |
|----------|------|--------|
| `tree.filterShow` or a click on the row of the filter starts typing into it, `filter.filterHide` or a click anywhere else stops it, and the filter stays | tests/interface__tree.rs i__click_on_filter_row_starts_typing - clicks everywhere<br>tests/interface__tree.rs i__filter_stays_after_typing - stops in each way | OK |
| After every key the open folder has only the items whose names contain what is typed | tests/interface__tree.rs i__filter_works_as_it_is_typed - types in two layouts, pastes and undoes | OK |
| A filter in lower case matches letters of both cases, a filter with a capital letter matches the case exactly | tests/interface__tree.rs i__capital_letter_in_filter_matches_case - Latin and Russian letters | OK |
| An empty filter is no filter: when its last character is deleted, the folder has all its items | tests/interface__tree.rs i__erased_filter_shows_all_items - erases it | OK |
| The filter is reset with `tree.filterReset`, when a file is opened, when another folder is opened and when the tree hides | tests/interface__tree.rs i__filter_is_reset_by_what_leaves_the_list - each way | OK |

**Changing items**

| Criteria | Test | Status |
|----------|------|--------|
| `tree.rename`, or a click with the right button on an item of the open folder, turns the name of the item into a line in its place, with the name selected without its extension; `rename.apply` gives the item the typed name | tests/interface__tree.rs i__rename_gives_typed_name - names of many kinds<br>tests/interface__tree.rs i__renamed_item_is_line_in_frame - looks at the row<br>tests/interface__tree.rs i__right_click_renames_item - clicks<br>tests/interface__tree.rs i__case_of_letters_changes_everywhere - where cases are not told apart | OK |
| `tree.trash` asks, and moves the selected item to the trash of the system, from where a file manager can restore it | tests/interface__tree.rs i__trash_takes_selected_item - files, folders and links<br>tests/interface__tree.rs i__trash_of_other_file_system_is_used - a file system of its own | OK |
| When the new name is taken, the tree asks, and moves the item that had it to the trash; nothing is ever overwritten | tests/interface__tree.rs i__taken_name_is_asked_about - a file, a folder, a link and a hidden one | OK |
| The open file plays on when it is renamed, moved to the trash or replaced here; under its new name it is still the current one | tests/interface__tree.rs i__file_plays_on_under_new_name - five kinds of files | OK |
| After `question.no` and `rename.cancel` everything is as it was before; a click anywhere else is the same answer | tests/interface__tree.rs i__no_leaves_everything_as_it_was - each key<br>tests/interface__tree.rs i__click_elsewhere_is_no - clicks everywhere | OK |
| What is typed or asked goes with its item when that one is renamed from outside, and ends when it is gone | tests/interface__tree.rs i__what_is_asked_goes_with_its_item - renames and deletes it | OK |
| When an item cannot be renamed or moved to the trash, the reason stands in the place of the question | tests/interface__tree.rs i__failure_is_told_in_place_of_question - a folder without permission and wrong names | OK |
| A question tells the keys that answer it | tests/interface__tree.rs i__question_shows_keys_and_cuts_name - several bindings | OK |

**How it looks**

| Criteria | Test | Status |
|----------|------|--------|
| The open file has a mark wherever the tree shows it, also under its new name | tests/interface__tree.rs i__open_file_is_marked - selects others, goes to other folders and renames it | OK |
| The item of the open folder under the cursor is highlighted | tests/interface__tree.rs i__item_under_cursor_is_highlighted - moves over both columns | OK |
| A name that does not fit in its row is cut in the middle with "…", so that its beginning and its end stay visible | tests/interface__tree.rs i__long_name_is_cut_in_middle - both columns<br>tests/interface__tree.rs i__question_shows_keys_and_cuts_name - in a question | OK |
| When the window is too small for the tree, the whole tree gets smaller to fit, with the same proportions | tests/interface__tree.rs i__tree_gets_smaller_in_small_window - windows of four sizes | OK |
| The file tree looks like the mockup | manual - compare with mockups/tree.svg, tree-filter.svg, tree-rename.svg and tree-question.svg | -- |
