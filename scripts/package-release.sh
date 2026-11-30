#!/bin/sh

set -eu

VERSION="${1:?usage: package-release.sh <version> <target>}"
TARGET="${2:?usage: package-release.sh <version> <target>}"

case "$TARGET" in
    aarch64-apple-darwin | x86_64-apple-darwin | aarch64-unknown-linux-gnu | x86_64-unknown-linux-gnu)
        ;;
    *)
        printf 'unsupported release target: %s\n' "$TARGET" >&2
        exit 1
        ;;
esac

ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
BINARY="$ROOT/target/$TARGET/dist/truespec"
PACKAGE_NAME="truespec-$TARGET"
PACKAGE_PARENT="$ROOT/target/release-package"
PACKAGE_DIR="$PACKAGE_PARENT/$PACKAGE_NAME"
OUTPUT_DIR="$ROOT/target/distrib"
ARCHIVE="$OUTPUT_DIR/$PACKAGE_NAME.tar.gz"

if [ ! -x "$BINARY" ]; then
    printf 'release binary is missing: %s\n' "$BINARY" >&2
    exit 1
fi

VERSION_OUTPUT="$("$BINARY" --version)"
if [ "$VERSION_OUTPUT" != "truespec $VERSION" ]; then
    printf "release binary reported '%s', expected 'truespec %s'\n" "$VERSION_OUTPUT" "$VERSION" >&2
    exit 1
fi

rm -rf "$PACKAGE_DIR"
mkdir -p "$PACKAGE_DIR" "$OUTPUT_DIR"
cp "$BINARY" "$PACKAGE_DIR/truespec"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$PACKAGE_DIR/"
chmod 755 "$PACKAGE_DIR/truespec"

rm -f "$ARCHIVE" "$ARCHIVE.sha256"
COPYFILE_DISABLE=1 COPY_EXTENDED_ATTRIBUTES_DISABLE=1 \
    tar -czf "$ARCHIVE" -C "$PACKAGE_PARENT" "$PACKAGE_NAME"

if command -v sha256sum >/dev/null 2>&1; then
    DIGEST="$(sha256sum "$ARCHIVE" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
    DIGEST="$(shasum -a 256 "$ARCHIVE" | awk '{ print $1 }')"
else
    printf 'SHA-256 generation requires sha256sum or shasum\n' >&2
    exit 1
fi

printf '%s  %s\n' "$DIGEST" "$(basename "$ARCHIVE")" >"$ARCHIVE.sha256"
printf 'Packaged %s\n' "$ARCHIVE"
