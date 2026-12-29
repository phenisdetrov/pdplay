#!/usr/bin/env bash
# Builds the player for other computers into target/pdplay. A program needs the glibc of the system it was built on or
# a newer one, so this is done in a container with an old one, 2.28. Needs only Docker.
set -euo pipefail
cd "$(dirname "$0")"

IMAGE=quay.io/pypa/manylinux_2_28_x86_64:2026.12.26-1
RUST=1.100.1

mkdir -p target
# The sources are copied, so that nothing in this folder is changed or taken from an earlier build.
docker run --rm -i -v "$PWD:/from:ro" -v "$PWD/target:/target" -e RUST="$RUST" -e OWNER="$(id -u):$(id -g)" \
    "$IMAGE" bash -euo pipefail <<'EOF'
dnf install -y -q --enablerepo=powertools ninja-build \
    alsa-lib-devel fontconfig-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel
curl -fsSL https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain "$RUST"
# meson needs a newer Python than that of the system.
export PATH="$HOME/.cargo/bin:/opt/python/cp312-cp312/bin:$PATH"

mkdir /pdplay
tar -C /from --exclude=./.git --exclude=./target --exclude=./third_party/ffmpeg/out \
    --exclude=./third_party/ffmpeg/build -c . | tar -C /pdplay -x
cd /pdplay
./third_party/ffmpeg/build.sh
cargo build --release --locked
install -m 755 target/release/pdplay /target
chown "$OWNER" /target/pdplay
EOF
