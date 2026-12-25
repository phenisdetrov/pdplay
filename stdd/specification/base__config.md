# Base: Config (Depends on: base__terminal.md)

What is it: the settings the player starts with, and where it finds them.
What isn't it: changing settings from inside the player; the player only reads the config. What a setting does is said where it is used.

The config is JSON. `behaviour` holds the settings below, `bind` the keys of the actions (interface__actions.md), `themes` the colors (interface__theme.md):

```
{
  "bind": { "clear": bool, "list": [ { "action": "keys", ["keys", "keys"] or null, "description": "text" } ] },
  "behaviour": [ { "setting": value, "description": "text" } ],
  "themes": [ { "name": { "color": "RRGGBB" }, "description": "text" } ]
}
```

| Setting | Values | Default | What it is | Used in |
|---------|--------|---------|------------|---------|
| `activatePanel` | `hover`, `always` | `hover` | the mode of the panel at start | interface__panel.md |
| `defaultVolume` | from 0 to 250 | 100 | the volume at start, in percent | interface__panel.md |
| `defaultSpeed` | from 25 to 250 in steps of 25 | 100 | the speed at start, in percent | interface__panel.md |
| `secondLaunch` | `replace`, `instance` | `replace` | what launching with another file does while the player is open | interface__window.md |
| `seekStep` | whole numbers above 0 | 5000 | the step of `player.seekForward` and `player.seekBackward`, in milliseconds | interface__actions.md |
| `seekSecondStep` | whole numbers above 0 | 30000 | the step of `player.seekForwardSecond` and `player.seekBackwardSecond`, in milliseconds | interface__actions.md |
| `treeShow` | `all`, `onlyVisible`, `onlyCapable` | `onlyCapable` | which items of a folder are shown | media__folder.md |
| `treeInOpensFile` | `true`, `false` | `false` | whether `tree.in` on a file opens it | interface__tree.md |
| `backgrounds` | a list of `RRGGBB`, `chess-dark`, `chess-light` | `["chess-dark", "chess-light", "000000", "FFFFFF"]` | what is under the transparent parts of a picture | interface__picture.md |
| `defaultTheme` | the name of a theme from `themes` | `dark` | the theme at start | interface__theme.md |
| `bitrateUnit` | `bit`, `byte` | `bit` | the unit of every bitrate; sizes are always in bytes | interface__bitrate.md, interface__inspector.md |
| `bindBy` | `xkb`, `scancode` | `xkb` | how a pressed key is recognized | interface__keys.md |

| Criteria | Test | Status |
|----------|------|--------|
| The config is the first of these files that exists: the path given with `-c`; `config.json` in `$PDPLAY_HOME_DIR`, `/etc/conf/pdplay`, `$XDG_CONFIG_HOME/pdplay`, `$HOME/.config/pdplay`, `pdplay` in each directory of `$XDG_CONFIG_DIRS`, `/etc/xdg/pdplay`, `/etc/pdplay` | tests/base__config.rs i__first_existing_config_is_used - removes them one after another | OK |
| When there is no file at the path given with `-c`, the player does not start and writes that to the terminal | tests/base__config.rs i__missing_given_config_stops_start - launches with a missing one | OK |
| Whatever the config leaves out, up to the whole config, has its default | tests/base__config.rs i__left_out_setting_has_its_default - leaves out each setting and all of them | OK |
| Every setting takes the values of the table and no other ones | tests/base__config.rs i__settings_take_only_their_values - right and wrong values of each<br>tests/base__config.rs i__player_starts_with_settings_of_config - looks at the player | OK |
| With an unknown setting, a repeated setting, a wrong value, a theme with a missing or unknown color, a repeated theme, an unknown key name or action in a binding, a repeated action, or a combination bound twice in one place, the player does not start and writes to the terminal what is wrong | tests/base__config.rs i__wrong_config_stops_start - launches with 47 wrong configs | OK |
| `description` changes nothing in how the player works | tests/base__config.rs i__description_changes_nothing - compares configs with and without it | OK |
| The default config that the player prints and writes has every setting with its default value and every action with its default keys or `null`, each with a description of what it does; the description of a setting says which values it takes | tests/base__config.rs i__default_config_describes_every_setting - reads all of it | OK |
