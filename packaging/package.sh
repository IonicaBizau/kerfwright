#!/usr/bin/env bash
# Collects a release build into dist/. Usage: packaging/package.sh NAME
set -euo pipefail
cd "$(dirname "$0")/.."
name="${1:-local}"
out="dist/kerfwright-$name"
rm -rf "$out"; mkdir -p "$out"
case "$(uname -s)" in
  Darwin)
    app="$out/Kerfwright.app/Contents"; mkdir -p "$app/MacOS"
    cp target/release/kerfwright "$app/MacOS/"; cp packaging/Info.plist "$app/"
    codesign --force --deep -s - "$out/Kerfwright.app"
    ln -s /Applications "$out/Applications"
    # A disk image with the app and an Applications shortcut. hdiutil sometimes finds the folder busy, so try again.
    for try in 1 2 3; do hdiutil create -volname Kerfwright -srcfolder "$out" -ov -format UDZO "$out.dmg" && break; sleep 5; done
    test -s "$out.dmg"; rm -rf "$out" ;;
  Linux) cp target/release/kerfwright packaging/kerfwright.desktop README.md "$out/"; tar -czf "$out.tar.gz" -C dist "kerfwright-$name"; rm -rf "$out" ;;
  *) cp target/release/kerfwright.exe README.md "$out/"
    powershell -NoProfile -Command "Compress-Archive -Force -Path '$out' -DestinationPath '$out.zip'" ;;
esac
