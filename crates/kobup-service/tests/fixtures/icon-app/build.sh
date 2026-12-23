#!/bin/sh
# Rebuilds ../icon-v1.apk and ../icon-v2.apk. Needs aapt2 and ANDROID_HOME.
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for v in 1 2; do
    aapt2 compile --dir "v$v" -o "$work/v$v.zip"
    aapt2 link -I "$ANDROID_HOME/platforms/android-36/android.jar" --manifest AndroidManifest.xml \
        --min-sdk-version 26 --target-sdk-version 36 --version-code "$v" --version-name "$v.0" \
        -o "../icon-v$v.apk" "$work/v$v.zip"
done
