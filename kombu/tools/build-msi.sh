#!/bin/sh
# Builds out/Kombu64.msi with the AI parts (run fetch-models.ps1,
# build-llama.ps1 and stage-update.sh first: the installer takes kombu_ai.exe
# from out/update and the runtime and models from out/ai).
set -e
repo=$(cd "$(dirname "$0")/../.." && pwd)
export MSYS_NO_PATHCONV=1
# Mozc takes the version as major.minor.build.revision: 0.1.0 (1) -> 0.1.0.1.
ver=$(sed -n "s/^version=//p" "$repo/kombu/VERSION" | tr -d "\r")
build=$(sed -n "s/^build=//p" "$repo/kombu/VERSION" | tr -d "\r")
version_env="--action_env=MOZC_VERSION=$ver.$build"
extra=$(cygpath -m "$repo/out" 2>/dev/null || echo "$repo/out")

cd "$repo/src"
bazelisk build --config release_build "$version_env" --action_env=KOMBU_EXTRA_DIR="$extra" //win32/installer:installer
msi=$(bazelisk cquery --config release_build --output=files //win32/installer:installer 2>/dev/null | tail -1)
cp -f "$msi" "$repo/out/Kombu64.msi"
chmod u+w "$repo/out/Kombu64.msi"
ls -la "$repo/out/Kombu64.msi"
