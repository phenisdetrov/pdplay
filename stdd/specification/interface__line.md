# Interface: Line (Depends on: interface__actions.md)

What is it: the line that text is typed into, the same one for the filter of the file tree and for renaming.
What isn't it: what is done with the text.

| Step | What it passes |
|------|----------------|
| character | one character |
| small word | a word between spaces, `/` and `\` |
| big word | a word between spaces |

| Criteria | Test | Status |
|----------|------|--------|
| The line works like a text field in Chrome, except for what is said below | tests/interface__line.rs i__line_changes_as_in_chrome - compares it with what Chrome 150 did with the same keys<br>tests/interface__line.rs i__characters_stay_whole - flags, accents and faces<br>tests/interface__line.rs i__selected_text_has_colors_of_mockup - looks at the colors | OK |
| The cursor moves by any step: back to the beginning of the step, forward to its end; and to the beginning and the end of the line | tests/interface__line.rs i__cursor_moves_by_steps - every step both ways | OK |
| Selecting moves the cursor by the same steps and selects what it passes; everything is selected at once | tests/interface__line.rs i__selecting_moves_cursor_too - every step both ways and everything | OK |
| Deleting takes what is selected; when nothing is selected, the step back or forward | tests/interface__line.rs i__deleting_takes_selection_or_step - every step both ways | OK |
| Cutting takes what is selected and leaves the clipboard as it was | tests/interface__line.rs i__cutting_leaves_clipboard - looks at the clipboard | OK |
| A click puts the cursor, a drag selects, a double click selects the big word, a triple click everything; over the line the mouse has the cursor for text | tests/interface__line.rs i__mouse_puts_cursor_and_selects - compares it with what Chrome 150 did with the same clicks | OK |
| A text that is longer than the line scrolls with the cursor | tests/interface__line.rs i__long_line_scrolls_with_cursor - moves, types and drags | OK |
