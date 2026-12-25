# Base: Config (Depends on: base__terminal.md)

What is it: the settings the player starts with, and where it finds them.
What isn't it: changing settings from inside the player; the player only reads the config. What a setting does is said where it is used.

The config is JSON. `behaviour` holds the settings below, `bind` the keys of the actions (interface__actions.md) and how a pressed key is recognized, `theme` the colors (interface__theme.md):

```
{
  "bind": {
    "clear": bool,
    "resolveBy": value,
    "description": "text",
    "list": [ { "action": "keys", ["keys", "keys"] or null, "description": "text" } ]
  },
  "behaviour": [ { "setting": value, "description": "text" } ],
  "theme": [ { "name": { "color": "RRGGBB" }, "description": "text" } ]
}
```

| Setting | Values | Default | What it is | Used in |
|---------|--------|---------|------------|---------|
| `panelModeCycle` | a list of `toggle`, `always`, `hover` | `["toggle", "always", "hover"]` | the modes of the panel | interface__panel.md |
| `panelActiveOnStartup` | `true`, `false` | `true` | whether the panel is shown at start when the first of `panelModeCycle` is `toggle` | interface__panel.md |
| `defaultVolume` | from 0 to 250 | 100 | the volume at start, in percent | interface__panel.md |
| `defaultSpeed` | from 25 to 300 in steps of 25 | 100 | the speed at start, in percent | interface__panel.md |
| `secondLaunch` | `replace`, `instance` | `replace` | what launching with another file does while the player is open | interface__window.md |
| `seekStep` | whole numbers from 0 to 3600000 | 3000 | the step of `player.seekForward` and `player.seekBackward`, in milliseconds | interface__actions.md |
| `seekSecondStep` | whole numbers from 0 to 3600000 | 10000 | the step of `player.seekForwardSecond` and `player.seekBackwardSecond`, in milliseconds | interface__actions.md |
| `treeContentFilter` | a list of `all`, `onlyVisible`, `onlyCapable` | `["all", "onlyVisible", "onlyCapable"]` | which items of a folder the file tree shows | media__folder.md, interface__tree.md |
| `treeInOpen` | `true`, `false` | `false` | whether `tree.in` on a file opens it | interface__tree.md |
| `background` | a list of `chessDark`, `chessLight`, `RRGGBB` | `["chessDark", "chessLight", "000000", "FFFFFF"]` | what is under the transparent parts of a picture | interface__picture.md |
| `bitrateUnit` | `bit`, `byte` | `bit` | the unit of every bitrate; sizes are always in bytes | interface__bitrate.md, interface__inspector.md |
| `speedStep` | 25, 50, 75, 100 | 25 | the step of `player.speedIncrease` and `player.speedDecrease`, in percent | interface__actions.md |
| `volumeStep` | whole numbers from 1 to 100 | 2 | the step of `player.volumeIncrease` and `player.volumeDecrease`, in percent | interface__actions.md |
| `repeatRate` | whole numbers from 1 to 100 | 20 | how many times a second a held key does its action | interface__actions.md |
| `messageTimeout` | whole numbers from 0 to 3600000 | 1000 | how long the panel shows the pressed key, in milliseconds | interface__panel.md |
| `osdTimeout` | whole numbers from 0 to 3600000 | 1000 | how long the OSD is shown, in milliseconds | interface__osd.md |
| `defaultSubtitle` | `true`, `false` | `true` | whether subtitles are visible at start | interface__subtitles.md |
| `subtitleScale` | a list of whole numbers from 10 to 1000 | `[100, 150, 200, 75]` | the sizes of the subtitles, in percent | interface__subtitles.md |
| `subtitleBackgroundColor` | a list of `RRGGBBAA` | `["080808BF", "000000FF", "00000000"]` | what is under the lines of the subtitles | interface__subtitles.md |
| `fontMono` | the name of a font of the system, or `monospace` for the one that the system uses | `monospace` | the font of the panel, the file tree and everything else with letters of equal width | interface__theme.md |
| `fontSans` | the name of a font of the system, or `sans-serif` for the one that the system uses | `sans-serif` | the font of the subtitles and of the drop field | interface__theme.md |
| `gotoPath` | a list of full paths of folders, `$NAME` in them is a variable of the environment | `["$HOME"]` | the folders that `tree.goTo` goes to | interface__tree.md |
| `resolveBy`, in `bind` | `scancode`, `xkb` | `scancode` | how a pressed key is recognized | interface__keys.md |

Of a setting that is a list, the first value is the one at start. A list is never empty.

| Criteria | Test | Status |
|----------|------|--------|
| The config is the first of these files that exists: the path given with `-c`; `config.json` in `$PDPLAY_HOME_DIR`, `/etc/conf/pdplay`, `$XDG_CONFIG_HOME/pdplay`, `$HOME/.config/pdplay`, `pdplay` in each directory of `$XDG_CONFIG_DIRS`, `/etc/xdg/pdplay`, `/etc/pdplay` | tests/base__config.rs i__first_existing_config_is_used - removes them one after another | OK |
| When there is no file at the path given with `-c`, the player does not start and writes that to the terminal | tests/base__config.rs i__missing_given_config_stops_start - launches with a missing one | OK |
| Whatever the config leaves out, up to the whole config, has its default | tests/base__config.rs i__left_out_setting_has_its_default - leaves out each setting and all of them | OK |
| A path of `gotoPath` that is not a full one, leads to no folder or has a variable that is not set is a wrong value, also when it is the default one | tests/base__config.rs i__folders_to_go_to_must_exist - paths of many kinds<br>tests/base__config.rs i__default_folder_must_exist - launches without a home folder | OK |
| The name of a font that the system does not have is a wrong value | tests/base__config.rs i__font_must_be_there - fonts that are there and that are not | -- |
| Every setting takes the values of the table and no other ones | tests/base__config.rs i__settings_take_only_their_values - right and wrong values of each<br>tests/base__config.rs i__player_starts_with_settings_of_config - looks at the player | OK |
| With an unknown setting, a repeated setting, a wrong value, a theme with a missing or unknown color, a repeated theme, no theme at all, an unknown key name or action in a binding, a repeated action, or a combination bound twice in one place, the player does not start and writes to the terminal what is wrong | tests/base__config.rs i__wrong_config_stops_start - launches with 65 wrong configs | OK |
| `description` changes nothing in how the player works | tests/base__config.rs i__description_changes_nothing - compares configs with and without it | OK |
| The default config that the player prints and writes has every setting with its default value and every action with its default keys, none without one, each with a description of what it does; the description of a setting says which values it takes | tests/base__config.rs i__default_config_describes_every_setting - reads all of it | OK |
