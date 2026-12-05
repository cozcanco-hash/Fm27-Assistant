#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 || "$2" != *.app ]]; then
  printf 'Run %s RELEASE_DIRECTORY OUTPUT.app\n' "$0" >&2
  exit 64
fi

release_dir=$1
app_path=$2
desktop_dir=$(cd "$(dirname "$0")/.." && pwd)
version=$(node -p 'require(process.argv[1]).version' "$desktop_dir/package.json")

if [[ -e "$app_path" || -L "$app_path" ]]; then
  printf 'Bundle already exists at %s\n' "$app_path" >&2
  exit 1
fi

for binary in fm27-assistant libfm27_native.dylib; do
  if [[ $(/usr/bin/lipo -archs "$release_dir/$binary") != arm64 ]]; then
    printf 'Expected an Apple Silicon build for %s\n' "$binary" >&2
    exit 1
  fi
done

mkdir -p "$(dirname "$app_path")"
staged=$(mktemp -d "$app_path.XXXXXXXX")
trap 'rm -rf -- "$staged"' EXIT

mkdir -p "$staged/Contents/MacOS" "$staged/Contents/Resources/native"
install -m 0755 "$release_dir/fm27-assistant" "$staged/Contents/MacOS/fm27-assistant"
install -m 0755 "$release_dir/libfm27_native.dylib" "$staged/Contents/Resources/native/libfm27_native.dylib"
install -m 0644 "$desktop_dir/src-tauri/icons/icon.icns" "$staged/Contents/Resources/icon.icns"

info="$staged/Contents/Info.plist"
cp "$desktop_dir/src-tauri/Info.plist" "$info"
/usr/bin/plutil -insert CFBundleIdentifier -string studio.kutra.fm27assistant "$info"
/usr/bin/plutil -insert CFBundleName -string "FM27 Assistant" "$info"
/usr/bin/plutil -insert CFBundleDisplayName -string "FM27 Assistant" "$info"
/usr/bin/plutil -insert CFBundleExecutable -string fm27-assistant "$info"
/usr/bin/plutil -insert CFBundleIconFile -string icon.icns "$info"
/usr/bin/plutil -insert CFBundlePackageType -string APPL "$info"
/usr/bin/plutil -insert CFBundleShortVersionString -string "$version" "$info"
/usr/bin/plutil -insert CFBundleVersion -string "$version" "$info"
/usr/bin/plutil -insert CFBundleSupportedPlatforms -json '["MacOSX"]' "$info"
/usr/bin/plutil -insert LSApplicationCategoryType -string public.app-category.sports "$info"
/usr/bin/plutil -insert LSMinimumSystemVersion -string "12.0" "$info"
/usr/bin/plutil -insert NSHighResolutionCapable -bool YES "$info"
/usr/bin/plutil -lint "$info"

mkdir "$app_path"
if ! /bin/mv "$staged/Contents" "$app_path/Contents"; then
  rmdir "$app_path"
  exit 1
fi
printf 'Created in-game bundle at %s\n' "$app_path"
