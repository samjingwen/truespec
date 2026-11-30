#!/bin/sh

set -eu

REPOSITORY="samjingwen/truespec"
VERSION="${TRUESPEC_VERSION:-latest}"
INSTALL_DIR="${TRUESPEC_INSTALL_DIR:-${HOME:?HOME must be set}/.local/bin}"
WORK_DIR=""
STAGED_BINARY=""

say() {
    printf '%s\n' "$*"
}

fail() {
    printf 'truespec installer: %s\n' "$*" >&2
    exit 1
}

cleanup() {
    if [ -n "$STAGED_BINARY" ]; then
        rm -f "$STAGED_BINARY"
    fi
    if [ -n "$WORK_DIR" ]; then
        rm -rf "$WORK_DIR"
    fi
}

trap cleanup 0
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

case "$VERSION" in
    latest)
        DEFAULT_DOWNLOAD_BASE="https://github.com/$REPOSITORY/releases/latest/download"
        ;;
    v[0-9]*)
        DEFAULT_DOWNLOAD_BASE="https://github.com/$REPOSITORY/releases/download/$VERSION"
        ;;
    *)
        fail "TRUESPEC_VERSION must be 'latest' or a tag beginning with 'v'"
        ;;
esac

DOWNLOAD_BASE="${TRUESPEC_DOWNLOAD_BASE:-$DEFAULT_DOWNLOAD_BASE}"
case "$DOWNLOAD_BASE" in
    https://*)
        CURL_PROTOCOL="=https"
        ;;
    file://*)
        if [ "${TRUESPEC_TEST_ALLOW_FILE:-}" != "1" ]; then
            fail "file downloads are reserved for installer tests"
        fi
        CURL_PROTOCOL="=file"
        ;;
    *)
        fail "download base must use HTTPS"
        ;;
esac

command -v curl >/dev/null 2>&1 || fail "curl is required"
command -v tar >/dev/null 2>&1 || fail "tar is required"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
    Darwin)
        case "$ARCH" in
            arm64 | aarch64)
                TARGET="aarch64-apple-darwin"
                ;;
            x86_64 | amd64)
                TARGET="x86_64-apple-darwin"
                ;;
            *)
                fail "unsupported macOS architecture: $ARCH"
                ;;
        esac
        ;;
    Linux)
        if command -v ldd >/dev/null 2>&1 && ldd --version 2>&1 | grep -qi musl; then
            fail "musl Linux is not supported by this release"
        fi
        case "$ARCH" in
            arm64 | aarch64)
                TARGET="aarch64-unknown-linux-gnu"
                ;;
            x86_64 | amd64)
                TARGET="x86_64-unknown-linux-gnu"
                ;;
            *)
                fail "unsupported Linux architecture: $ARCH"
                ;;
        esac
        ;;
    *)
        fail "unsupported operating system: $OS"
        ;;
esac

ARCHIVE="truespec-$TARGET.tar.gz"
CHECKSUM="$ARCHIVE.sha256"
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/truespec-install.XXXXXX")"

download() {
    curl \
        --proto "$CURL_PROTOCOL" \
        --proto-redir "$CURL_PROTOCOL" \
        --tlsv1.2 \
        --fail \
        --location \
        --silent \
        --show-error \
        --output "$2" \
        "$1"
}

say "Downloading TrueSpec ${VERSION} for ${TARGET}"
download "$DOWNLOAD_BASE/$ARCHIVE" "$WORK_DIR/$ARCHIVE"
download "$DOWNLOAD_BASE/$CHECKSUM" "$WORK_DIR/$CHECKSUM"

EXPECTED="$(awk 'NR == 1 { print $1 }' "$WORK_DIR/$CHECKSUM")"
if [ "${#EXPECTED}" -ne 64 ]; then
    fail "published checksum is malformed"
fi
case "$EXPECTED" in
    *[!0-9a-fA-F]*)
        fail "published checksum is malformed"
        ;;
esac

if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "$WORK_DIR/$ARCHIVE" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
    ACTUAL="$(shasum -a 256 "$WORK_DIR/$ARCHIVE" | awk '{ print $1 }')"
elif command -v openssl >/dev/null 2>&1; then
    ACTUAL="$(openssl dgst -sha256 "$WORK_DIR/$ARCHIVE" | awk '{ print $NF }')"
else
    fail "SHA-256 verification requires sha256sum, shasum, or openssl"
fi

if [ "$ACTUAL" != "$EXPECTED" ]; then
    fail "checksum verification failed for $ARCHIVE"
fi

EXPECTED_ENTRY="truespec-$TARGET/truespec"
tar -tzf "$WORK_DIR/$ARCHIVE" >"$WORK_DIR/archive-entries"
ENTRY_COUNT="$(grep -Fxc "$EXPECTED_ENTRY" "$WORK_DIR/archive-entries" || true)"
if [ "$ENTRY_COUNT" != "1" ]; then
    fail "archive must contain exactly one $EXPECTED_ENTRY"
fi

SOURCE_BINARY="$WORK_DIR/truespec"
tar -xOzf "$WORK_DIR/$ARCHIVE" "$EXPECTED_ENTRY" >"$SOURCE_BINARY"
chmod 755 "$SOURCE_BINARY"
if ! VERSION_OUTPUT="$("$SOURCE_BINARY" --version)"; then
    fail "downloaded executable cannot run on this system"
fi
case "$VERSION" in
    latest)
        case "$VERSION_OUTPUT" in
            "truespec "[0-9]*)
                ;;
            *)
                fail "downloaded executable reported an invalid version"
                ;;
        esac
        ;;
    *)
        EXPECTED_VERSION="truespec ${VERSION#v}"
        if [ "$VERSION_OUTPUT" != "$EXPECTED_VERSION" ]; then
            fail "downloaded executable reported '$VERSION_OUTPUT', expected '$EXPECTED_VERSION'"
        fi
        ;;
esac

mkdir -p "$INSTALL_DIR"
STAGED_BINARY="$(mktemp "$INSTALL_DIR/.truespec.XXXXXX")"
cp "$SOURCE_BINARY" "$STAGED_BINARY"
chmod 755 "$STAGED_BINARY"
mv -f "$STAGED_BINARY" "$INSTALL_DIR/truespec"
STAGED_BINARY=""

say "Installed $VERSION_OUTPUT to $INSTALL_DIR/truespec"
case ":${PATH:-}:" in
    *":$INSTALL_DIR:"*)
        ;;
    *)
        say "Add $INSTALL_DIR to PATH to run truespec directly."
        ;;
esac
