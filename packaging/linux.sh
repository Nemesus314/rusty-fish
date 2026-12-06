#!/bin/bash
# Builds the Linux package for download: the fish as one file that asks
# nothing of the system, with license, guide and notices, as a .tar.gz.
#
# Nemesus on 25 November 2026 (translated from German), after the Windows
# package was out: "after that we can talk about what we can do for the Linux
# package", and on the way to do it: "Static, build here".
#
# How to call it, under Linux from the folder of the repository:
#
#     bash packaging/linux.sh
#
# Needed: Rust with the target x86_64-unknown-linux-musl
# (`rustup target add x86_64-unknown-linux-musl`), the C compiler for it
# (`musl-gcc`, under Debian and Ubuntu the package musl-tools), python3 and git.
#
# Why static: a program built the usual way asks for the C library of the
# system it was built on, in at least that system's version. Built on a new
# Ubuntu, it does not start on an older server. Built statically, it brings
# everything along. Measured on 25 November 2026: the build worked at the
# first attempt, also with the parts in C (aws-lc, SQLite); the program
# asks for no library, reaches the network encrypted and stops cleanly on
# SIGTERM.
#
# As in the Windows package, the paths of the source files, which the
# compiler otherwise writes into the program, are replaced, and the script
# aborts if this user's folder is still in it.
#
# Named limits:
# - The program was started on two systems, once each way round (25 November
#   2026): built in WSL (Ubuntu 26.04), started under Linux Mint 22.3; built
#   under Mint, started in WSL. That it runs elsewhere follows from its
#   asking for nothing; a real server is not among them.
# - x86-64 only.
# - The build folder is under `target/package-build`. If the repository is on
#   a slow drive or one shared with Windows (WSL: /mnt/…), set
#   PACKAGE_BUILD_DIR to a folder in the Linux file system.

set -euo pipefail

TARGET=x86_64-unknown-linux-musl
ADDRESS=https://github.com/Nemesus314/rusty-fish

fail() {
    echo "packaging: $*" >&2
    exit 1
}
say() { echo "== $*"; }

[ -f Cargo.toml ] && [ -d packaging ] || fail "run this from the folder of the repository: bash packaging/linux.sh"
for tool in cargo musl-gcc python3 git tar sha256sum readelf; do
    command -v "$tool" > /dev/null || fail "missing: $tool"
done

REPO="$PWD"
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[ -n "$VERSION" ] || fail "cannot read the version from Cargo.toml"
# A drive that belongs to Windows appears under WSL as that of another owner;
# for these calls the repository counts as valid all the same.
gitc() { git -c safe.directory="$REPO" "$@"; }
COMMIT="$(gitc rev-parse HEAD)"
# The package names the commit it is built from. With open changes that
# statement would not be true.
OPEN="$(gitc status --porcelain)"
if [ -n "$OPEN" ] && [ "${1:-}" != "--with-open-changes" ]; then
    fail "there are changes that are not committed; the package names its commit.
$OPEN"
fi

BUILD="${PACKAGE_BUILD_DIR:-$REPO/target/package-build}"
NAME="RustyFish-$VERSION-linux-x64"
PACKAGES="$REPO/target/package"
# The folder is put together in the Linux file system, not in the repository.
# Measured on 25 November 2026: when it was on a Windows drive (WSL, /mnt/…),
# every file in the archive carried the rights 0777, writable and executable
# for everyone, because such a drive knows no Linux rights.
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
OUT="$STAGE/$NAME"

say "building the fish"
# With the separator 0x1f, so that a path with spaces stays whole. For the
# parts in C the same idea with the switch of the C compiler.
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"$'\x1f'"--remap-path-prefix=$REPO=rusty-fish" \
CFLAGS="-ffile-prefix-map=$HOME=~ -ffile-prefix-map=$REPO=rusty-fish" \
CARGO_PROFILE_RELEASE_STRIP="${PACKAGE_STRIP:-symbols}" \
    cargo build --release --locked -p rusty-fish --target "$TARGET" --target-dir "$BUILD" 2>&1 | tail -n 1
FISH="$BUILD/$TARGET/release/rusty-fish"
[ -x "$FISH" ] || fail "the build left no program at $FISH"

# Static means: the program names no library that it needs.
if readelf -d "$FISH" 2> /dev/null | grep -q NEEDED; then
    fail "the program is not statically linked: $(readelf -d "$FISH" | grep NEEDED | tr -s ' ' | tr '\n' ' ')"
fi
if grep -a -q -- "$HOME/" "$FISH" || grep -a -q -- "$REPO/" "$FISH"; then
    fail "the program still carries paths of this machine ($HOME or $REPO)"
fi

say "putting the folder together"
mkdir -m 755 "$OUT"
mkdir -p "$PACKAGES"
install -m 755 "$FISH" "$OUT/rusty-fish"
install -m 644 LICENSE GUIDE.md packaging/rusty-fish.service "$OUT/"
sed -e "s/{version}/$VERSION/g" -e "s/{commit}/$COMMIT/g" packaging/README-linux.txt > "$OUT/README.txt"

say "collecting the notices of the parts"
python3 packaging/notices.py "$TARGET" "$VERSION" "$COMMIT" rusty-fish > "$OUT/THIRD-PARTY-NOTICES.txt"
chmod 644 "$OUT/README.txt" "$OUT/THIRD-PARTY-NOTICES.txt"

# Without this user's name and number in the archive.
tar -C "$STAGE" --owner=0 --group=0 --numeric-owner -czf "$PACKAGES/$NAME.tar.gz" "$NAME"
# Only the program is executable, and nothing is writable for others.
LISTED="$(tar -tvzf "$PACKAGES/$NAME.tar.gz")"
WRONG="$(printf '%s\n' "$LISTED" | grep -v -e '^drwxr-xr-x ' -e '^-rw-r--r-- ' -e '^-rwxr-xr-x .*/rusty-fish$' || true)"
[ -z "$WRONG" ] || fail "the archive carries rights it should not:
$WRONG"

say "done"
echo "file:    $PACKAGES/$NAME.tar.gz ($(stat -c %s "$PACKAGES/$NAME.tar.gz") bytes)"
echo "sha256:  $(sha256sum "$PACKAGES/$NAME.tar.gz" | cut -d ' ' -f 1)"
echo "version: $VERSION, commit $COMMIT"
echo "program: $("$OUT/rusty-fish" --version), $(stat -c %s "$OUT/rusty-fish") bytes, statically linked"
echo "source:  $ADDRESS"
