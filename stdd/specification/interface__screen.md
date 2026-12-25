# Interface: Screen (Depends on: interface__window.md, interface__theme.md)

What is it: what is in the window when no file is open: the no-file screen, and the error screen when the file has failed.
What isn't it: opening another file from there (interface__window.md, interface__tree.md).

Both have a field that a file can be dropped on and a log of three rows: `wd`, the directory the player was launched from, `path`, the path to the file, and `error`, why it has failed.

| Criteria | Test | Status |
|----------|------|--------|
| `path` is exactly what the player was given | tests/interface__screen.rs i__path_is_shown_as_given - paths of many kinds | OK |
| `error` is the name of the function that failed and everything it returned; on the no-file screen it tells how to launch the player with a file | tests/interface__screen.rs i__error_names_function_and_what_it_returned - both screens | OK |
| A `wd` or `path` that does not fit in its row is cut in the middle with "…", so that its beginning and its end stay visible | tests/interface__screen.rs i__long_wd_and_path_are_cut_in_middle - long ones | OK |
| A line of `error` that is wider than the log wraps to the next line | tests/interface__screen.rs i__long_error_line_wraps - a long one | OK |
| When `error` is higher than its place, it scrolls there, and the rest of the screen stays where it is | tests/interface__screen.rs i__error_scrolls_in_its_place - turns the wheel | OK |
| While part of `error` is hidden below, its bottom edge fades out | tests/interface__screen.rs i__error_fades_while_hidden_below - looks at its bottom edge | OK |
| The copy icon in the log and `error.copyReport` copy all three rows as plain text, `wd: `, `path: ` and `error: ` with their values, each from a new line, with everything that is cut out or hidden | tests/interface__screen.rs i__whole_log_is_copied - with the icon and with the key | OK |
| After the log is copied, the copy icon is a check mark for 1.5 seconds | tests/interface__screen.rs i__copied_log_shows_check_mark - waits 1.5 seconds | OK |
| When the window is too small for the screen, everything on it gets smaller to fit, with the same proportions | tests/interface__screen.rs i__screen_gets_smaller_in_small_window - windows of several sizes | OK |
| The no-file screen looks like the mockup | manual - compare with mockups/empty.svg | -- |
| The error screen looks like the mockup | manual - compare with mockups/open-error.svg | -- |
