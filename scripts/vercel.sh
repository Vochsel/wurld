#!/bin/sh
# Builds the site (landing page, studio, viewer) on Vercel, whose machines have Node but no Rust.
# `vercel.json` calls it; it works the same on any x86-64 Linux with Node:
#
#   sh scripts/vercel.sh install && sh scripts/vercel.sh build     # writes web/dist
#
# Cargo's downloads and build products go to .vercel/cache, which Vercel keeps between builds.
set -eu

RUST=1.100.1
# The crate pins wasm-bindgen to this version; the CLI must match exactly (web/scripts/build-wasm.mjs).
BINDGEN=0.2.131
BINDGEN_SHA256=98086fb6ceb07d67906c476c7d1ea86fa1a0c6b8ccf5d1023acdaf7088fec862
FFMPEG_STATIC=5.3.0

root=$(cd "$(dirname "$0")/.." && pwd)
tools=$root/.vercel/tools
export RUSTUP_HOME="$tools/rustup" RUSTUP_INIT_SKIP_PATH_CHECK=yes
export CARGO_HOME="$root/.vercel/cache/cargo"
export CARGO_TARGET_DIR="$root/.vercel/cache/target"
export PATH="$tools/bin:$CARGO_HOME/bin:$PATH"
fetch() { curl --proto '=https' --tlsv1.2 -fsSL --retry 4 --retry-delay 2 -o "$2" "$1"; }

case "${1:-}" in
install)
    mkdir -p "$tools/bin" "$CARGO_HOME" "$CARGO_TARGET_DIR"
    fetch https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init "$tools/rustup-init"
    chmod +x "$tools/rustup-init"
    "$tools/rustup-init" -y --no-modify-path --profile minimal \
        --default-toolchain "$RUST" --target wasm32-unknown-unknown

    name=wasm-bindgen-$BINDGEN-x86_64-unknown-linux-musl
    fetch "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$BINDGEN/$name.tar.gz" "$tools/$name.tar.gz"
    echo "$BINDGEN_SHA256  $tools/$name.tar.gz" | sha256sum -c -
    tar -xzf "$tools/$name.tar.gz" -C "$tools"
    cp "$tools/$name/wasm-bindgen" "$tools/bin/"

    # The viewer's sounds and globe are converted with ffmpeg. Without it the site still builds,
    # and hides both, so a failed download does not stop a deploy.
    if ! command -v ffmpeg >/dev/null; then
        npm install --prefix "$tools/ffmpeg" --no-audit --no-fund "ffmpeg-static@$FFMPEG_STATIC" &&
            cp "$tools/ffmpeg/node_modules/ffmpeg-static/ffmpeg" "$tools/bin/" ||
            echo "warning: no ffmpeg: the viewer will have no sound and no globe"
        rm -rf "$tools/ffmpeg"
    fi

    cd "$root/web" && npm ci --include=dev --no-audit --no-fund
    ;;
build)
    cd "$root/web" && npm run build
    ls "$root/web/dist"
    du -sh "$root/.vercel/cache"/*
    ;;
*)
    echo "usage: vercel.sh install | build" >&2
    exit 2
    ;;
esac
