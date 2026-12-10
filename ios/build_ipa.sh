#!/bin/bash
# Собирает неподписанный MatrixPlayer.ipa (нужен macOS с Xcode). AltStore / Sideloadly подписывают его при установке.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="$PWD/out"
APP="$OUT/Payload/MatrixPlayer.app"
rm -rf "$OUT"
mkdir -p "$APP"

export IPHONEOS_DEPLOYMENT_TARGET=15.0
export CARGO_PROFILE_RELEASE_STRIP=none   # иначе пропадут функции mp_*
rustup target add aarch64-apple-ios
cargo build --release --lib --target aarch64-apple-ios

SDK="$(xcrun --sdk iphoneos --show-sdk-path)"
xcrun --sdk iphoneos swiftc -parse-as-library -swift-version 5 -O \
    -target arm64-apple-ios15.0 -sdk "$SDK" \
    -import-objc-header ios/include/matrix_player.h \
    ios/Sources/*.swift \
    -L target/aarch64-apple-ios/release -lmatrix_player \
    -lc++ -lresolv -liconv \
    -framework UIKit -framework AVFoundation -framework MediaPlayer \
    -framework CoreText -framework CoreGraphics -framework UniformTypeIdentifiers \
    -o "$APP/MatrixPlayer"

cp ios/Info.plist "$APP/Info.plist"
cp ios/Icons/*.png "$APP/"
printf 'APPL????' > "$APP/PkgInfo"
(cd "$OUT" && zip -qry MatrixPlayer.ipa Payload)
echo "Готово: $OUT/MatrixPlayer.ipa"
