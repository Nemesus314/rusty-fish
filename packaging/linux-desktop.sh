#!/bin/bash
# Builds the package for Linux with a desktop: the window and the fish in one
# folder, with license, guide and notices, as a .tar.gz.
#
# Nemesus on 25 November 2026, after the packages for Windows and for servers
# were out, proposed extending his lab by a Linux Mint in a virtual machine,
# for a version for people who use Linux on their PC. On the form, that day
# (translated from German): "Own desktop package", next to the one for
# servers.
#
# How to call it, under Linux from the folder of the repository, one after
# the other:
#
#     bash packaging/linux.sh
#     bash packaging/linux-desktop.sh
#
# The fish and its license notices come from the package for servers, which
# `packaging/linux.sh` built from the same commit: the same statically linked
# fish, not a second build. If it is not in `target/package`, PACKAGE_SERVER
# names the file. The window is built by this script itself.
#
# Needed: Flutter with the tools for Linux (clang, cmake, ninja-build,
# pkg-config, libgtk-3-dev), python3 and git; for the fish, what
# `packaging/linux.sh` names.
#
# On which machine: on an older Linux. The window is not a static program. It
# asks for GTK 3 and the C library of the system, in at least the version of
# the machine it was built on; built on an older Linux it also starts on
# newer ones. Measured on 25 November 2026: built under Linux Mint 22.3
# (base Ubuntu 24.04, glibc 2.39) it asks for glibc 2.34 or newer.
#
# The fish asks for nothing and may be built elsewhere; only its version and
# its commit are checked. On 25 November 2026 it first came from WSL (Ubuntu
# 26.04) and started under Mint. Nemesus after that (translated from German):
# "I think we should catch up on that next", the Mint being his lab under
# Linux with a desktop as well. Since then both packages are made in one
# place. Measured there, with one processor: the static build 57 minutes, the
# window 25 seconds; the fish built that way also started under Ubuntu 26.04
# (WSL).
#
# As in the other packages, the script aborts if this user's folder or name
# is in a file of the window. Measured on 25 November 2026 at midday: Flutter
# does not write them in, unlike the Rust compiler. On the evening of the
# same day, with the first part with machine code of its own (the file
# dialog for "Export…" and "Import…"), it did write two in; since then the
# window is built in a copy under /tmp/rusty-fish-build, and the search paths
# of the libraries are checked.
#
# Named limits:
# - The window was started only under Linux Mint 22.3 (Cinnamon, X11), in a
#   virtual machine. Other systems and Wayland: not seen.
# - x86-64 only.
# - No entry in the start menu and no icon of its own: one starts the file
#   `rusty_fish_desk` in the unpacked folder.

set -euo pipefail

ADDRESS=https://github.com/Nemesus314/rusty-fish

fail() {
    echo "packaging: $*" >&2
    exit 1
}
say() { echo "== $*"; }

[ -f Cargo.toml ] && [ -d packaging ] && [ -d desk ] || fail "run this from the folder of the repository: bash packaging/linux-desktop.sh"
for tool in flutter python3 git tar sha256sum readelf objdump; do
    command -v "$tool" > /dev/null || fail "missing: $tool"
done

REPO="$PWD"
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[ -n "$VERSION" ] || fail "cannot read the version from Cargo.toml"
gitc() { git -c safe.directory="$REPO" "$@"; }
COMMIT="$(gitc rev-parse HEAD)"
# The package names the commit it is built from. With open changes that
# statement would not be true.
OPEN="$(gitc status --porcelain)"
if [ -n "$OPEN" ] && [ "${1:-}" != "--with-open-changes" ]; then
    fail "there are changes that are not committed; the package names its commit.
$OPEN"
fi

NAME="RustyFish-$VERSION-linux-desktop-x64"
PACKAGES="$REPO/target/package"
SERVER="${PACKAGE_SERVER:-$PACKAGES/RustyFish-$VERSION-linux-x64.tar.gz}"
SERVER_NAME="RustyFish-$VERSION-linux-x64"
[ -f "$SERVER" ] || fail "the package for servers is missing: $SERVER
build it first with: bash packaging/linux.sh (or name the file in PACKAGE_SERVER)"

# The folder is put together in the Linux file system, not in the repository;
# see `packaging/linux.sh`.
STAGE="$(mktemp -d)"
# Where the window is built; see below.
BUILD=/tmp/rusty-fish-build
trap 'rm -rf "$STAGE" "$BUILD"' EXIT
OUT="$STAGE/$NAME"

say "taking the fish from the package for servers"
mkdir "$STAGE/server"
tar -C "$STAGE/server" -xzf "$SERVER" "$SERVER_NAME/rusty-fish" "$SERVER_NAME/README.txt" "$SERVER_NAME/THIRD-PARTY-NOTICES.txt"
FROM="$STAGE/server/$SERVER_NAME"
# The same version and the same commit: otherwise the package would carry a
# fish that its readme file does not name.
grep -q "version $VERSION, commit $COMMIT\$" "$FROM/README.txt" || fail "the package for servers is not from this commit:
$(grep 'version .*, commit ' "$FROM/README.txt" || echo '(it names none)')
wanted: version $VERSION, commit $COMMIT"
FISH="$FROM/rusty-fish"
if readelf -d "$FISH" 2> /dev/null | grep -q NEEDED; then
    fail "the fish is not statically linked"
fi
[ "$("$FISH" --version)" = "rusty-fish $VERSION" ] || fail "the fish calls itself $("$FISH" --version), not $VERSION"

say "building the window"
# In a copy in a place that says nothing about this machine, and so without
# leftovers of an earlier build. Since the window carries a part with
# machine code of its own (`file_selector`, 25 November 2026), Flutter writes
# into it the place of a file that it creates while building
# (`…/desk/.dart_tool/flutter_build/dart_plugin_registrant.dart`). Measured
# that day: built in the repository, the user's folder was in `libapp.so`
# that way, and this script aborted at the test below.
# What is copied is what git knows or would know: no build output.
rm -rf "$BUILD"
mkdir -m 700 "$BUILD"
gitc ls-files -co --exclude-standard -z -- desk | tar -c --null -T - | tar -x -C "$BUILD"
(cd "$BUILD/desk" && FLUTTER_SUPPRESS_ANALYTICS=true flutter build linux --release 2>&1 | tail -n 2)
BUNDLE="$BUILD/desk/build/linux/x64/release/bundle"
[ -x "$BUNDLE/rusty_fish_desk" ] || fail "the build left no window at $BUNDLE"

# Neither this user's folder nor name in any file of the window.
TRACES="$(grep -a -r -l -e "$HOME/" -e "$REPO/" -e "/$(id -un)/" "$BUNDLE" || true)"
[ -z "$TRACES" ] || fail "the window still carries paths of this machine:
$TRACES"
# And no file looks for its libraries in a fixed place: only next to itself.
for file in "$BUNDLE/rusty_fish_desk" "$BUNDLE"/lib/*.so; do
    SEARCH="$(readelf -d "$file" | sed -n 's/.*(R\(UN\)\{0,1\}PATH).*\[\(.*\)\]/\2/p')"
    case "$SEARCH" in
        '' | '$ORIGIN' | '$ORIGIN/lib') ;;
        *) fail "$(basename "$file") looks for its libraries in a fixed place: $SEARCH" ;;
    esac
done

say "putting the folder together"
mkdir -m 755 "$OUT"
mkdir -p "$PACKAGES"
cp -r "$BUNDLE/." "$OUT/"
install -m 755 "$FISH" "$OUT/rusty-fish"
install -m 644 LICENSE GUIDE.md "$OUT/"
install -m 644 "$FROM/THIRD-PARTY-NOTICES.txt" "$OUT/THIRD-PARTY-NOTICES.txt"
GLIBC="$(objdump -T "$OUT/rusty_fish_desk" "$OUT"/lib/*.so | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -n 1 | cut -d _ -f 2)"
[ -n "$GLIBC" ] || fail "cannot tell which C library the window asks for"
sed -e "s/{version}/$VERSION/g" -e "s/{commit}/$COMMIT/g" -e "s/{glibc}/$GLIBC/g" \
    packaging/README-linux-desktop.txt > "$OUT/README.txt"

say "collecting the notices of the parts"
[ -f "$OUT/data/flutter_assets/NOTICES.Z" ] || fail "the window has no notices"
{
    echo "Notices of the parts the window (rusty_fish_desk) is built from,"
    echo "as Flutter collects them. Rusty Fish $VERSION."
    echo
    python3 -c 'import gzip, sys; sys.stdout.buffer.write(gzip.open(sys.argv[1]).read())' \
        "$OUT/data/flutter_assets/NOTICES.Z"
} > "$OUT/THIRD-PARTY-NOTICES-window.txt"

# The rights fixed, whatever defaults this machine creates files with:
# folders open for reading, files readable only, executable only the two
# programs.
find "$OUT" -type d -exec chmod 755 {} +
find "$OUT" -type f -exec chmod 644 {} +
chmod 755 "$OUT/rusty_fish_desk" "$OUT/rusty-fish"

# Without this user's name and number in the archive.
tar -C "$STAGE" --owner=0 --group=0 --numeric-owner -czf "$PACKAGES/$NAME.tar.gz" "$NAME"
LISTED="$(tar -tvzf "$PACKAGES/$NAME.tar.gz")"
WRONG="$(printf '%s\n' "$LISTED" | grep -v -e '^drwxr-xr-x ' -e '^-rw-r--r-- ' \
    -e "^-rwxr-xr-x .* $NAME/rusty-fish\$" -e "^-rwxr-xr-x .* $NAME/rusty_fish_desk\$" || true)"
[ -z "$WRONG" ] || fail "the archive carries rights it should not:
$WRONG"

say "done"
echo "file:    $PACKAGES/$NAME.tar.gz ($(stat -c %s "$PACKAGES/$NAME.tar.gz") bytes)"
echo "sha256:  $(sha256sum "$PACKAGES/$NAME.tar.gz" | cut -d ' ' -f 1)"
echo "version: $VERSION, commit $COMMIT"
echo "window:  asks for GTK 3 and glibc $GLIBC or newer"
echo "fish:    $("$OUT/rusty-fish" --version), $(stat -c %s "$OUT/rusty-fish") bytes, statically linked"
echo "source:  $ADDRESS"
