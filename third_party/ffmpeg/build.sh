#!/usr/bin/env bash
# Builds the pinned static ffmpeg (demuxers and decoders only) into third_party/ffmpeg/out.
# dav1d decodes AV1 for it. nasm is built here too, because both need it for fast decoders and it may
# not be installed. So may meson, which builds dav1d; it runs from its sources.
set -euo pipefail
cd "$(dirname "$0")"

FFMPEG=9.1
DAV1D=1.5.5
VULKAN_HEADERS=1.4.369 # The newer ones lack a name that this ffmpeg uses.
NASM=3.02
MESON=1.13.1
JOBS=$(nproc)
# These libraries read files that anyone may have made. Copying past the end of a buffer ends the player then.
FORTIFY=-D_FORTIFY_SOURCE=3

fetch() { # url sha256
    local file=build/${1##*/}
    [[ -f $file ]] || curl -fL --no-progress-meter -o "$file" "$1"
    echo "$2  $file" | sha256sum -c --quiet
    tar -xf "$file" -C build
}

mkdir -p build
fetch "https://www.nasm.us/pub/nasm/releasebuilds/$NASM/nasm-$NASM.tar.xz" "$(<nasm.sha256)"
fetch "https://github.com/mesonbuild/meson/releases/download/$MESON/meson-$MESON.tar.gz" "$(<meson.sha256)"
fetch "https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D/dav1d-$DAV1D.tar.xz" "$(<dav1d.sha256)"
fetch "https://github.com/KhronosGroup/Vulkan-Headers/archive/refs/tags/v$VULKAN_HEADERS.tar.gz" "$(<vulkan-headers.sha256)"
fetch "https://ffmpeg.org/releases/ffmpeg-$FFMPEG.tar.xz" "$(<ffmpeg.sha256)"

out=$PWD/out
if [[ ! -x build/tools/bin/nasm ]]; then
    (cd "build/nasm-$NASM" && ./configure --prefix="$PWD/../tools" >/dev/null && make -j"$JOBS" >/dev/null && install -D nasm ../tools/bin/nasm)
fi

export PATH="$PWD/build/tools/bin:$PATH"
(
    cd "build/dav1d-$DAV1D"
    python3 "../meson-$MESON/meson.py" setup made --prefix="$out" --libdir=lib --buildtype=release \
        --default-library=static -Db_staticpic=true -Denable_tools=false -Denable_tests=false \
        -Dc_args="$FORTIFY" >/dev/null
    ninja -C made install >/dev/null
)

mkdir -p "$out/include"
cp -r "build/Vulkan-Headers-$VULKAN_HEADERS/include/"{vulkan,vk_video} "$out/include"

cd "build/ffmpeg-$FFMPEG"
# swresample stays only because ffmpeg's own Opus decoder needs it.
# ffmpeg's own AV1 decoder works only on top of a hardware one; without it dav1d takes its place.
# hls and concat are playlists, vobsub is an index: they open other files than the one the user has chosen.
PKG_CONFIG_LIBDIR="$out/lib/pkgconfig" ./configure \
    --prefix="$out" --pkg-config-flags=--static \
    --enable-static --disable-shared --enable-pic \
    --disable-autodetect --disable-network --enable-libdav1d \
    --enable-vulkan --extra-cflags="-I$out/include $FORTIFY" \
    --disable-programs --disable-doc --disable-debug \
    --disable-avdevice --disable-avfilter --disable-swscale \
    --disable-encoders --disable-muxers --disable-demuxer=hls,concat,vobsub \
    --disable-hwaccels --enable-hwaccel=h264_vulkan,hevc_vulkan,vp9_vulkan,av1_vulkan \
    --disable-protocols --enable-protocol=file
make -s -j"$JOBS" 2>build.log || { tail -n 30 build.log; exit 1; }
make -s install >/dev/null

cd ../..
rm -rf build
