# Interface: Keys (Depends on: base__config.md)

What is it: how a combination of keys is written in the config, and which one is pressed.
What isn't it: what a combination does (interface__actions.md).

A combination is any number of modifiers and one key, joined with `+`, in lower case: `ctrl+shift+p`.

| Keys | Names |
|------|-------|
| Modifier, either side | `ctrl` `alt` `shift` `super` |
| Modifier, left | `lctrl` `lalt` `lshift` `lsuper` |
| Modifier, right | `rctrl` `ralt` `rshift` `rsuper` |
| Letters and digits | `a` to `z`, `0` to `9` |
| Signs | `` ` `` `-` `=` `[` `]` `\` `;` `'` `,` `.` `/` |
| Arrows | `left` `right` `up` `down` |
| Navigation | `home` `end` `pageup` `pagedown` `insert` `delete` |
| Numeric keypad | `kp0` to `kp9` `kpplus` `kpminus` `kpmultiply` `kpdivide` `kpdot` `kpenter` |
| Service | `capslock` `numlock` `scrolllock` `printscreen` `pause` `menu` |
| Other | `space` `enter` `tab` `backspace` `escape`, `f1` to `f12` |

| Criteria | Test | Status |
|----------|------|--------|
| Every key has the name of the table, with both values of `resolveBy` | tests/interface__keys.rs i__every_key_has_its_name - every name of the table | OK |
| The order of the modifiers in a combination does not matter | tests/interface__keys.rs i__order_of_modifiers_does_not_matter - both orders | OK |
| A key has the same name with and without shift: `shift+/`, `shift+=` | tests/interface__keys.rs i__shift_does_not_change_name_of_key - signs and digits | OK |
| A modifier without a side is either of the two, a modifier with a side only that one | tests/interface__keys.rs i__modifier_without_side_matches_both - both sides | OK |
| When two combinations match, the one that names the side of the modifier is meant | tests/interface__keys.rs i__combination_with_side_goes_first - both listed | OK |
| Modifiers that were pressed before the window got the keyboard count | tests/interface__keys.rs i__keys_held_elsewhere_count_after_focus - keys held before the focus | OK |
| With `resolveBy` set to `scancode`, a key is recognized by its place on the keyboard and has the name of that place in the US layout | tests/interface__keys.rs i__scancode_goes_by_place_on_keyboard - other layouts | OK |
| With `resolveBy` set to `xkb`, a key is recognized by the keyboard settings of the system, including keys that are remapped there, and has its name from the first Latin layout in them, whichever layout is active | tests/interface__keys.rs i__xkb_goes_by_keyboard_settings - another layout and remapped keys<br>tests/interface__keys.rs i__xkb_names_keys_by_first_latin_layout - a Cyrillic or Greek layout among two Latin ones | OK |
| With `resolveBy` set to `xkb` and no Latin layout in those settings, a key is recognized by its place on the keyboard | tests/interface__keys.rs i__xkb_without_latin_layout_goes_by_place - only layouts without Latin letters | OK |
