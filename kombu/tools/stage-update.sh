#!/bin/sh
# Builds Kombu and copies the files that update-kombu.ps1 installs into out/update/,
# under their installed names.
set -e
repo=$(cd "$(dirname "$0")/../.." && pwd)
src="$repo/src"
out="$repo/out/update"
export MSYS_NO_PATHCONV=1
# Mozc takes the version as major.minor.build.revision: 0.1.0 (1) -> 0.1.0.1.
ver=$(sed -n "s/^version=//p" "$repo/kombu/VERSION" | tr -d "\r")
build=$(sed -n "s/^build=//p" "$repo/kombu/VERSION" | tr -d "\r")
version_env="--action_env=MOZC_VERSION=$ver.$build"

(cd "$repo/kombu/settings" && cargo build --release)
(cd "$repo/kombu/ai" && cargo build --release)
cp "$repo/kombu/settings/target/release/kombu-settings.exe" "$src/win32/installer/kombu_tool.exe"

cd "$src"
targets="//renderer/win32:win32_renderer_main //server:mozc_server_win //win32/broker:mozc_broker_main //win32/cache_service:mozc_cache_service //win32/tip:mozc_tip32 //win32/tip:mozc_tip64"
bazelisk build --config release_build "$version_env" $targets
files=$(bazelisk cquery --config release_build --output=files "set($targets)" 2>/dev/null)

mkdir -p "$out"
rm -f "$out"/*
for f in $files; do
  case "$f" in
    *win32_renderer_main.exe) n=kombu_renderer.exe ;;
    *mozc_server_win.exe) n=kombu_server.exe ;;
    *mozc_broker_main.exe) n=kombu_broker.exe ;;
    *mozc_cache_service.exe) n=kombu_cache_service.exe ;;
    *mozc_tip32.dll) n=kombu_tip32.dll ;;
    *mozc_tip64.dll) n=kombu_tip64.dll ;;
    *) continue ;;
  esac
  cp -L "$f" "$out/$n"
  chmod u+w "$out/$n"
done
cp "$repo/kombu/settings/target/release/kombu-settings.exe" "$out/kombu_tool.exe"
cp "$repo/kombu/ai/target/release/kombu-ai.exe" "$out/kombu_ai.exe"
ls -la "$out"
