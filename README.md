<div align="center">

<img src="readme/icon.svg" width="160" alt="">

# PDplay

</div>

PDplay is a viewer for video, audio and images. It is written in Rust and runs on Linux, under Wayland and X11. All file types are opened in the same window and share one set of key bindings.

<img src="readme/windows.webp" alt="A film with subtitles in two languages, the file tree, the inspector with the bitrate graph, and the color picker over a photo">

## Components

| Component | Implementation |
|---|---|
| Demuxing and decoding | FFmpeg 9.1, with dav1d for AV1, both linked statically |
| Hardware decoding | Vulkan Video, through FFmpeg: H.264, HEVC, VP9, AV1 |
| Images | `image` crate, `resvg` for SVG, `jxl-oxide` for JPEG XL, FFmpeg for AVIF and HEIC |
| Sound | ALSA, also through PipeWire and PulseAudio |
| Window and interface | GPUI, rendered on the GPU |
| Playback, seeking, sync | own backend in Rust |

## Features

* The program is a single executable. The FFmpeg libraries of the system are not used.
* Supported formats include H.264, HEVC, AV1, VP9, ProRes, FLAC, Opus, MP3, JPEG, PNG, GIF, WebP, AVIF, HEIC, JPEG XL and SVG. See [the list of formats](stdd/specification/media__formats.md).
* Hardware decoding runs on the Vulkan device that draws the window. Decoded frames stay in video memory and are not copied through system memory.
* Software decoding is used for all other codecs, for video below 1280x720, and when the device does not support a stream or fails while decoding it.
* GIF, APNG and animated WebP are handled as video, with pause, seeking and frame stepping.
* Images of up to 4 GB uncompressed, about 32000x32000 pixels, are supported. Only the visible part is uploaded to the GPU.
* Subtitles are read from SRT files, several at once, or from the default SRT or MP4 text track of the file. The text of each file can be moved separately.
* A pixel color picker, a bitrate graph and an inspector for streams, EXIF and tags are built in.
* The file tree supports filtering, renaming and moving to the trash. Files are never overwritten or permanently deleted.
* Keys are matched by scancode, independent of the keyboard layout. Matching by layout is optional.
* There is no network access. FFmpeg is built without network support and with the `file` protocol only.
* No state is kept on disk: no history, no cache, no playback positions.

## Installation

The [latest release](../../releases/latest) contains `pdplay__linux64.zip` with a single file, the `pdplay` binary.

Requirements:

* x86-64 Linux with glibc 2.28 or newer, e.g. Debian 10, Ubuntu 20.04, RHEL 8 or later
* a GPU with a Vulkan driver; only NVIDIA has been tested
* ALSA, xcb, xkbcommon, fontconfig

On Arch Linux, the libraries are installed with:

```bash
sudo pacman -S --needed alsa-lib libxcb libxkbcommon libxkbcommon-x11 vulkan-icd-loader fontconfig
```

The binary can be placed in any directory listed in `PATH`, e.g. `~/.local/bin`:

```bash
unzip pdplay__linux64.zip
mkdir -p ~/.local/bin
install -m 755 pdplay ~/.local/bin/
```

### Usage

```
pdplay [-c config] [-p file [-s subtitle]...]
pdplay -cw path
pdplay -cp
pdplay -h
```

| Option | Description |
|---|---|
| `-p`, `--play` | open a file |
| `-s`, `--subtitle` | show an SRT file over it, can be repeated |
| `-c` | use the given config |
| `-cw`, `--config-write` | write the default config to a file, replacing an existing one |
| `-cp`, `--config-print` | print the default config to stdout |
| `-h`, `--help` | print the syntax of the arguments |

For example, to play a video with two subtitle files:

```bash
pdplay -p film.mkv -s english.srt -s russian.srt
```

Without `-p` an empty window is opened. Files can then be dropped on it or opened from the file tree.

If PDplay is already running, the file replaces the one in the open window. With `secondLaunch` set to `instance` in the config, it is opened in a new window.

### Keys

The default bindings are listed below. All of them can be changed in the config.

While a file is open:

| Key | Action |
|---|---|
| `space` | pause or resume |
| `h`, `l` or `left`, `right` | seek backward/forward by 3 seconds, with `shift` by 10 seconds |
| `,`, `.` | step to the previous/next frame and pause |
| `shift+,`, `shift+.` | open the previous/next file of the directory |
| `j`, `k` or `down`, `up` | decrease/increase volume, with `shift` speed |
| `m` | toggle mute |
| `ctrl+m` | reset volume |
| `r` | toggle repeat |
| `s` | toggle subtitles |
| `shift+s`, `ctrl+s` | cycle subtitle size, subtitle background |
| `alt+s` | reset subtitle positions |
| `c` | show the color picker |
| `i` | toggle the inspector |
| `g` | toggle the bitrate graph |
| `b` | cycle the background of transparent images and video |
| `x` | toggle pixelation: show the pixels of enlarged images and video as sharp squares |
| `p` | toggle the panel, in its `toggle` mode |
| `shift+p` | cycle panel modes |
| `t` | cycle themes |
| `tab` | show the file tree |
| `q` | quit |

File tree:

| Key | Action |
|---|---|
| `j`, `k` or `down`, `up` | select the next/previous item |
| `l`, `h` or `right`, `left` | enter the selected directory, go to the parent directory |
| `enter`, `space` | open the selected file |
| `f` | edit the name filter, `enter` or `escape` ends editing |
| `ctrl+f` | reset the filter |
| `shift+f` | cycle the content: all items, no hidden items, only directories and supported files |
| `g` | go to the home directory, or cycle through the directories of `gotoPath` |
| `r` | rename, `enter` applies, `escape` cancels |
| `d` | move to the trash, after confirmation |
| `y`, `n` or `enter`, `escape` | confirm, decline |
| `tab`, `escape` | hide the file tree |

Color picker and inspector:

| Key | Action |
|---|---|
| `h`, `j`, `k`, `l` or arrows | move the picker by one pixel |
| `enter` | copy the color and close the picker |
| `space` | pause or resume |
| `c`, `escape` | close the picker |
| `i`, `escape` | close the inspector |

Text input, in the filter and while renaming:

| Key | Action |
|---|---|
| `left`, `right` | move by a character, with `ctrl` by a word, with `alt` by a space-separated word |
| `shift` with the above | select |
| `ctrl+q`, `ctrl+e` | go to the beginning/end |
| `backspace` | delete backward, with `ctrl` or `alt` by a word as above, with `shift` forward |
| `ctrl+a`, `ctrl+c`, `ctrl+v` | select all, copy, paste |
| `ctrl+x` | delete the selection, the clipboard is not changed |
| `ctrl+z`, `ctrl+shift+z` | undo, redo |

On the empty and error screens, `tab` shows the file tree and `ctrl+c` copies the log.

`ctrl+q` quits at any time except during text input.

Mouse:

| Button | Action |
|---|---|
| wheel | zoom |
| middle, drag | move the picture |
| middle, click | fit the picture to the window |
| left, drag | move subtitles |
| left, click | copy the color, while the picker is shown |
| right, click | reset volume or speed, on its slider |

### Configuration

The config is a JSON file and is optional. It is read once at startup. The default config contains all bindings, settings and themes with a description of each. It is written to a file with:

```bash
mkdir -p ~/.config/pdplay
pdplay -cw ~/.config/pdplay/config.json
```

The following locations are searched in order. Only the first file found is used, files are not merged.

1. the path given with `-c`
2. `$PDPLAY_HOME_DIR/config.json`
3. `/etc/conf/pdplay/config.json`
4. `$XDG_CONFIG_HOME/pdplay/config.json`
5. `$HOME/.config/pdplay/config.json`
6. `pdplay/config.json` in each directory of `$XDG_CONFIG_DIRS`
7. `/etc/xdg/pdplay/config.json`
8. `/etc/pdplay/config.json`

Omitted entries keep their default values. The following example is a complete config. It sets the seek step to 5 seconds and the initial volume to 80%, and binds `escape` to quit in addition to `q`:

```json
{
  "behaviour": [
    { "seekStep": 5000 },
    { "defaultVolume": 80 }
  ],
  "bind": {
    "list": [
      { "player.quit": ["q", "escape"] }
    ]
  }
}
```

Keys listed for an action replace its default keys; `null` removes them. If the config contains an error or the file given with `-c` does not exist, PDplay prints an error and exits.

## Building from source

Rust, gcc, make, curl, python3 and ninja are required, in addition to the libraries listed under [Installation](#installation).

1. Build FFmpeg and dav1d. The script downloads sources of fixed versions, verifies their SHA-256 checksums and builds static libraries with demuxers and decoders only. This takes a few minutes and is needed once. nasm and meson are also provided by the script.

    ```bash
    ./third_party/ffmpeg/build.sh
    ```

2. Build PDplay:

    ```bash
    cargo build --release
    ```

The resulting binary is `target/release/pdplay`. It requires the glibc version of the build system or newer.

The released binary is built in a container with glibc 2.28, so that it also runs on older distributions. Only Docker is required:

```bash
./release.sh
```

The resulting binary is `target/pdplay`.

## License

PDplay is licensed under the GNU General Public License version 3. See the file [LICENSE](LICENSE) for details.

FFmpeg is licensed under the LGPL version 2.1 or later, dav1d under the BSD 2-Clause license, GPUI under the Apache License 2.0.
