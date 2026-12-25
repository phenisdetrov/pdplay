# Base: Terminal (Depends on: --)

What is it: the commands the player is launched with, and what it writes to the terminal.
What isn't it: controlling a player that is already open.

```
pdplay -h|--help
pdplay [-c path] [-p|--play path {-s|--subtitle path}]
pdplay -cw|--config-write path
pdplay -cp|--config-print
```

A message has the form `REALM: WHO: MSG`: the stage of the work, the object, a complete statement.

| Criteria | Test | Status |
|----------|------|--------|
| `-p path` launches the player with the file | tests/base__terminal.rs i__play_launches_with_file - an open player gets what the real program was launched with | OK |
| `pdplay` without `-p` launches the player without a file | tests/base__terminal.rs i__play_launches_with_file - the program goes on to its own window | OK |
| Each `-s path` after `-p path` launches it with this file as subtitles too | tests/base__terminal.rs i__play_launches_with_file - an open player gets them<br>tests/base__terminal.rs i__wrong_subtitles_stop_start - and wrong ones | OK |
| `-c path` gives the config to launch with | tests/base__terminal.rs i__play_launches_with_file - launches with two configs | OK |
| `-cw path` writes the default config to the path, replacing the file that is there | tests/base__terminal.rs i__config_write_replaces_file - writes twice | OK |
| `-h` or `--help` anywhere among the arguments prints the syntax of the arguments in EBNF and nothing else is done | tests/base__terminal.rs i__help_prints_syntax - alone, among right and wrong arguments, in a terminal | OK |
| `-cp` prints the default config to stdout and nothing else | tests/base__terminal.rs i__config_print_prints_only_default_config - in a terminal and not | OK |
| With arguments that do not fit these commands, such as two files after `-p`, the player does not start and writes to the terminal what is wrong | tests/base__terminal.rs i__wrong_arguments_stop_start - 24 wrong launches | OK |
| When the memory of the computer runs out, the system ends the player before other programs | tests/base__terminal.rs i__player_is_ended_first_without_memory - asks the system what it has noted for the running program | OK |
| Without a display the player does not start and writes that to the terminal | tests/base__terminal.rs i__without_display_player_does_not_start - without one and with one that is not there | OK |
| Every message has the form `REALM: WHO: MSG`, on one line and without control characters, whatever is in the names it tells | tests/base__terminal.rs i__messages_have_realm_who_and_msg - every kind, also with control characters in names | OK |
| In a terminal `REALM: WHO:` is bold bright white, and `MSG` is green for success, red for an error and bold bright white for the rest | tests/base__terminal.rs i__messages_have_realm_who_and_msg - runs the program in a terminal | OK |
| When stdout is not a terminal, the messages have no color | tests/base__terminal.rs i__messages_have_realm_who_and_msg - runs the program with a pipe | OK |
| All messages go to stdout, errors too | tests/base__terminal.rs i__messages_have_realm_who_and_msg - stderr stays empty | OK |
| The exit code is 0 on success and 1 on any error | tests/base__terminal.rs i__messages_have_realm_who_and_msg - looks at the exit code of each | OK |
