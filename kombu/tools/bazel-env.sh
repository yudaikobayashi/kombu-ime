# Shared by stage-update.sh and build-msi.sh (sourced; $repo must be set).
# Both builds must pass exactly the same flags: any difference in --action_env
# makes Bazel treat it as another configuration and rebuild all of Mozc.
export MSYS_NO_PATHCONV=1
# Mozc takes the version as major.minor.build.revision: 0.1.0 (1) -> 0.1.0.1.
ver=$(sed -n "s/^version=//p" "$repo/kombu/VERSION" | tr -d "\r")
build=$(sed -n "s/^build=//p" "$repo/kombu/VERSION" | tr -d "\r")
extra=$(cygpath -m "$repo/out" 2>/dev/null || echo "$repo/out")
bazel_flags="--config release_build --action_env=MOZC_VERSION=$ver.$build --action_env=KOMBU_EXTRA_DIR=$extra"
# Extra flags from the environment (CI: the disk cache).
bazel_flags="$bazel_flags ${KOMBU_BAZEL_FLAGS:-}"
