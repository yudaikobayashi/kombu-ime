#!/bin/sh
# Builds out/Kombu64.msi with the AI parts (run fetch-models.ps1,
# build-llama.ps1 and stage-update.sh first: the installer takes kombu_ai.exe
# from out/update and the runtime and models from out/ai).
set -e
repo=$(cd "$(dirname "$0")/../.." && pwd)
. "$repo/kombu/tools/bazel-env.sh"

cd "$repo/src"
bazelisk build $bazel_flags //win32/installer:installer
msi=$(bazelisk cquery $bazel_flags --output=files //win32/installer:installer 2>/dev/null | tail -1)
cp -f "$msi" "$repo/out/Kombu64.msi"
chmod u+w "$repo/out/Kombu64.msi"
ls -la "$repo/out/Kombu64.msi"
