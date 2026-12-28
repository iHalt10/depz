#!/bin/bash
# NOTE: Builds the static Linux binary and packs it for a GitHub release: dist/depz-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz and its .sha256.
# NOTE: Needs the musl target once: rustup target add x86_64-unknown-linux-musl
set -euo pipefail

TARGET=x86_64-unknown-linux-musl

cd "$(git rev-parse --show-toplevel)"

version="v$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
if [ "$(git describe --tags --exact-match 2>/dev/null || true)" != "$version" ]; then
    echo "WARNING: HEAD is not tagged $version" >&2
fi
[ -z "$(git status --porcelain)" ] || echo "WARNING: the work tree is not clean" >&2

cargo build --release --locked --target "$TARGET"

name="depz-$version-$TARGET"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
cp "target/$TARGET/release/depz" LICENSE README.md "$stage/$name/"

mkdir -p dist
tar -czf "dist/$name.tar.gz" -C "$stage" "$name"
(cd dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
echo "dist/$name.tar.gz"
cat "dist/$name.tar.gz.sha256"
