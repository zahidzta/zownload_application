#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

set -euo pipefail

# linuxdeploy strips staged AppDir binaries and shared libraries. These engine
# files are verified data resources copied or extracted into app data before
# execution. Preserve their audited bytes while stripping the app binary and
# bundled libraries.
is_protected_engine_path() {
  case "$1" in
    */bundle/appimage/*.AppDir/usr/lib/*/binaries/yt-dlp|\
    */bundle/appimage/*.AppDir/usr/lib/*/binaries/yt-dlp_linux.zip|\
    */bundle/appimage/*.AppDir/usr/lib/*/binaries/qjs|\
    */bundle/appimage/*.AppDir/usr/lib/*/binaries/ffmpeg|\
    */bundle/appimage/*.AppDir/usr/lib/*/binaries/ffprobe)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

filtered_args=()
target_count=0
kept_target_count=0
expect_value=0
after_dashdash=0

for arg in "$@"; do
  if [[ "$expect_value" -eq 1 ]]; then
    filtered_args+=("$arg")
    expect_value=0
    continue
  fi

  if [[ "$after_dashdash" -eq 0 ]]; then
    case "$arg" in
      --)
        after_dashdash=1
        filtered_args+=("$arg")
        continue
        ;;
      -I|-O|-F|-o|-R|-K|-N|-L|-G|\
      --input-target|--output-target|--target|--remove-section|\
      --remove-relocations|--keep-symbol|--strip-symbol|--localize-symbol|\
      --keep-global-symbol|--output-file)
        filtered_args+=("$arg")
        expect_value=1
        continue
        ;;
      -*)
        filtered_args+=("$arg")
        continue
        ;;
    esac
  fi

  target_count=$((target_count + 1))
  if is_protected_engine_path "$arg"; then
    continue
  fi
  kept_target_count=$((kept_target_count + 1))
  filtered_args+=("$arg")
done

if [[ "$target_count" -gt 0 && "$kept_target_count" -eq 0 ]]; then
  exit 0
fi

exec /usr/bin/strip "${filtered_args[@]}"
