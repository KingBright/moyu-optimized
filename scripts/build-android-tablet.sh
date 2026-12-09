#!/usr/bin/env bash
# MoYu · build a tablet APK from the same pond sources.
# It differs from the phone build in three ways: its own package id so both can be installed,
# the full 4K beds (the GL renderer scales them to the device texture limit), and larger
# touch controls injected into the staged stylesheet for large coarse-pointer screens.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="1.2.9"
VERSION_CODE=9
PACKAGE="com.bichi.koipond.tablet"
STAGE="$ROOT/build/android-tablet"
OUT="$ROOT/dist/MoYu-$VERSION-Tablet.apk"

# Prefer the checked-in Windows tools; the macOS/Linux layout keeps the original path as a fallback.
SDK_ROOT="${ANDROID_BUILD:-$ROOT/.build-tools/android}"
BT="$SDK_ROOT/android-14"
AJ="$SDK_ROOT/android-34/android.jar"
if [[ ! -f "$AJ" ]]; then
  SDK_ROOT="${ANDROID_BUILD:-$HOME/android-build}"
  BT="$SDK_ROOT/bt/android-14"
  AJ="$SDK_ROOT/plat/android-34/android.jar"
fi
[[ -f "$AJ" ]] || { echo "缺少 Android 平台 android.jar：$AJ" >&2; exit 1; }
find_tool() { [[ -x "$1/$2" ]] && echo "$1/$2" || echo "$1/$2.exe"; }
AAPT2="$(find_tool "$BT" aapt2)"
ZIPALIGN="$(find_tool "$BT" zipalign)"
[[ -x "$AAPT2" ]] || { echo "缺少 aapt2：$AAPT2" >&2; exit 1; }
[[ -x "$ZIPALIGN" ]] || { echo "缺少 zipalign：$ZIPALIGN" >&2; exit 1; }
PY="${PYTHON:-python3}"
if ! "$PY" --version >/dev/null 2>&1; then PY=python; fi
command -v "$PY" >/dev/null || { echo "缺少 Python" >&2; exit 1; }

echo "▸ Refreshing the shared 4K artwork and offline data…"
node "$ROOT/scripts/embed.mjs"

echo "▸ Staging the tablet Android project…"
rm -rf "$STAGE"
mkdir -p "$STAGE/assets/assets" "$STAGE/build/classes" "$STAGE/build/dex"
cp -R "$ROOT/android/java" "$STAGE/java"
cp -R "$ROOT/android/res" "$STAGE/res"
cp "$ROOT/android/AndroidManifest.xml" "$STAGE/AndroidManifest.xml"
"$PY" - "$STAGE" "$PACKAGE" <<'PY'
import sys
from pathlib import Path
stage, package = Path(sys.argv[1]), sys.argv[2]
manifest = stage / 'AndroidManifest.xml'
text = manifest.read_text(encoding='utf-8')
text = text.replace('package="com.bichi.koipond"', f'package="{package}"')
# Keep the Java package shared; only the APK identity and manifest components change.
text = text.replace('android:name=".MainActivity"', 'android:name="com.bichi.koipond.MainActivity"')
text = text.replace('android:name=".PondWallpaperService"', 'android:name="com.bichi.koipond.PondWallpaperService"')
manifest.write_text(text, encoding='utf-8')
strings = stage / 'res/values/strings.xml'
text = strings.read_text(encoding='utf-8')
text = text.replace('<string name="app_name">MoYu</string>', '<string name="app_name">MoYu 平板</string>')
text = text.replace('一方碧潭作桌面', '平板上的一方碧潭')
strings.write_text(text, encoding='utf-8')
PY

echo "▸ Copying the pond at tablet resolution…"
for f in index.html core.js art.js gl.js scene.js audio.js app.js style.css; do cp "$ROOT/$f" "$STAGE/assets/$f"; done
cat >> "$STAGE/assets/style.css" <<'CSS'

/* Tablet build: larger finger targets and panels on coarse-pointer screens of at least 800×600.
   Phones keep the compact layout, and a desktop browser never enters this branch. */
@media (pointer: coarse) and (min-width: 800px) and (min-height: 600px) {
  #pond {
    --card-w:360px; --card-pad:20px 24px 18px; --card-r:16px;
    --pill-w:320px; --pill-h:58px; --pill-r:29px;
    --corner-top:calc(42px + var(--safe-top,0px));
    --corner-right:calc(44px + var(--safe-right,0px));
  }
  .masthead h1 {font-size:38px;letter-spacing:10px}
  .masthead p {font-size:10px;letter-spacing:3px}
  .seal {width:45px;height:55px;font-size:28px}
  .verse {left:calc(56px + var(--safe-left,0px))}
  .verse>span {font-size:20px;letter-spacing:10px}
  .weather-card .weather-top {font-size:13px;min-height:40px}
  .weather-card .weather-top .icon-button {width:42px;height:42px}
  .dock-button {min-height:66px;padding:11px 5px;font-size:12px}
  .dock-button svg {width:22px;height:22px}
  .pill-cell {height:56px;min-width:56px;font-size:13px}
  .pill-clock {font-size:17px}
  .pill-cell svg {width:18px;height:18px}
  .weather-card .pond-hint {font-size:11px}
  dialog {width:680px;max-width:calc(100vw - 48px)}
  .panel-header,.panel-content,#panel-content {padding-left:34px;padding-right:34px}
  h2 {font-size:31px}
  .description,.setting-row {font-size:13px}
  input[type=text],select {font-size:14px}
  .fish-preview canvas {height:190px}
  .fish-grid {grid-template-columns:repeat(4,minmax(0,1fr));max-height:320px}
  .weather-option {font-size:13px}
}
CSS
for f in pond-runtime.png pond-summer-runtime.png pond-autumn-runtime.png pond-winter-runtime.png \
  pond-spring-thumb.jpg pond-summer-thumb.jpg pond-autumn-thumb.jpg pond-winter-thumb.jpg \
  pond-data.js audio-data.js lotus-original.png favicon.svg; do
  cp "$ROOT/assets/$f" "$STAGE/assets/assets/$f"
done
# The 4K q90 bed generated above, not the 2560 phone version.
cp "$ROOT/assets/pond-bed.js" "$STAGE/assets/assets/pond-bed.js"
mkdir -p "$STAGE/assets/assets/audio"
cp "$ROOT/assets/audio/SOURCES.md" "$STAGE/assets/assets/audio/SOURCES.md"

echo "▸ Building and signing…"
cd "$STAGE"
"$AAPT2" compile --dir res -o build/res.zip
"$AAPT2" link -o build/unsigned.apk -I "$AJ" --manifest AndroidManifest.xml -A assets build/res.zip \
  --min-sdk-version 24 --target-sdk-version 34 --version-code "$VERSION_CODE" --version-name "$VERSION"
javac -encoding UTF-8 --release 11 -Xlint:all -Xlint:-options -classpath "$AJ" -d build/classes \
  $(find java/com/bichi/koipond -name '*.java')
java -Xmx1024M -cp "$BT/lib/d8.jar" com.android.tools.r8.D8 --release --lib "$AJ" \
  --output build/dex $(find build/classes -name '*.class')
# aapt2 on Windows writes backslash ZIP entries; write classes.dex and normalise them together.
"$PY" "$ROOT/build/fix-apk.py" build/unsigned.apk build/dex/classes.dex build/fixed.apk
"$ZIPALIGN" -f 4 build/fixed.apk build/aligned.apk
KS="$ROOT/android/build/bichi.keystore"
if [[ ! -f "$KS" ]]; then
  keytool -genkeypair -keystore "$KS" -alias bichi -keyalg RSA -keysize 2048 \
    -validity 10000 -storepass bichipond -keypass bichipond -dname "CN=Bichi Koi Pond" >/dev/null 2>&1
fi
cp "$KS" build/bichi.keystore
java -Xmx1024M -jar "$BT/lib/apksigner.jar" sign --ks build/bichi.keystore \
  --ks-pass pass:bichipond --key-pass pass:bichipond --out build/MoYu.apk build/aligned.apk
java -jar "$BT/lib/apksigner.jar" verify --verbose build/MoYu.apk >/dev/null
mkdir -p "$ROOT/dist"
cp build/MoYu.apk "$OUT"
echo "✓ $OUT"
echo "  包名 $PACKAGE，$VERSION（code $VERSION_CODE），4K 底图"
