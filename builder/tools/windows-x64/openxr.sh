# shellcheck shell=bash disable=SC2034   # (PACK and VERSION: make.sh reads them)
# windows-x64/openxr (builder/tools/make.sh): openxr_loader.dll, Khronos' OpenXR loader for x86-64 from Khronos' own
# release of the version third_party/openxr's headers are, put beside the game for the headset (gpu/vk/vk_headset.cpp).
# Only the DLL: third_party/openxr's notices are the repository's.
grep -qwF "OpenXR $OPENXR_VER" third_party/openxr/PROVENANCE.md ||
    { echo "windows-x64/openxr: third_party/openxr/PROVENANCE.md names another OpenXR version: change it with this"; exit 1; }
fetch "https://github.com/KhronosGroup/OpenXR-SDK-Source/releases/download/release-$OPENXR_VER/openxr_loader_windows-$OPENXR_VER.zip" \
    openxr-loader-win.zip "$OPENXR_LOADER_WINDOWS_SHA256"
S=$WINDOWS_DEPS/openxr
rm -rf "$S" && mkdir -p "$S"
unzip -q -o -j "$DL/openxr-loader-win.zip" x64/bin/openxr_loader.dll -d "$S"
chmod 0644 "$S/openxr_loader.dll"
PACK=$S
VERSION=$OPENXR_VER
