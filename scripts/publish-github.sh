#!/bin/zsh
# MoYu · publish to GitHub: push to the fork and release the built apps.
# Needs the GitHub CLI signed in to the owning account:  gh auth login
# Builds are taken from dist/ (run the scripts/build-*.sh first), renamed to plain ASCII for the release.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO="${REPO:-KingBright/moyu-optimized}"
VERSION="${VERSION:-1.2.9}"
RELEASE_TAG="${RELEASE_TAG:-v$VERSION-optimized.1}"
BRANCH="${BRANCH:-optimized}"
GH="${GH:-$(command -v gh || true)}"
[[ -n "$GH" ]] || { echo "GitHub CLI not found: https://cli.github.com (or set GH=/path/to/gh)"; exit 1; }
"$GH" auth status >/dev/null 2>&1 || { echo "Sign in first:  gh auth login"; exit 1; }
cd "$ROOT"

echo "▸ Collecting the apps…"
OUT="$ROOT/build/release"; rm -rf "$OUT"; mkdir -p "$OUT"
# The dmg is built on a Mac. Publishing from Windows/Linux must not fail without it; build it
# later on a Mac and upload the arch-named file.
found=0
for dmg in "dist/MoYu-$VERSION-macOS-"*.dmg(N); do
  name="${dmg##*/}"
  cp "$dmg" "$OUT/${name/MoYu-$VERSION-/MoYu-$VERSION-optimized-}"
  found=1
done
if [ "$found" = 0 ] && [ -f "dist/MoYu-$VERSION.dmg" ]; then
  cp "dist/MoYu-$VERSION.dmg" "$OUT/MoYu-$VERSION-optimized-macOS.dmg"
  found=1
fi
if [ "$found" = 0 ]; then
  echo "  (no macOS dmg in dist; build it on a Mac and upload afterwards)"
fi
cp "dist/MoYu-Windows-$VERSION.zip" "$OUT/MoYu-$VERSION-optimized-Windows.zip"
if [[ -f dist/MoYu.apk ]]; then
  cp dist/MoYu.apk "$OUT/MoYu-$VERSION-optimized-Android.apk"
fi
if [[ -f "dist/MoYu-$VERSION-Tablet.apk" ]]; then
  cp "dist/MoYu-$VERSION-Tablet.apk" "$OUT/MoYu-$VERSION-optimized-Tablet.apk"
fi
cp "dist/MoYu-$VERSION.exe" "$OUT/MoYu-$VERSION-optimized-Windows.exe"
(cd dist && zip -qr -X "$OUT/MoYu-$VERSION-optimized-Web.zip" index.html style.css core.js art.js gl.js scene.js audio.js app.js project.json assets -x '*.DS_Store')
(cd "$OUT" && shasum -a 256 MoYu-* > SHA256SUMS.txt)

echo "▸ Repository $REPO…"
git push "https://github.com/$REPO.git" "HEAD:refs/heads/$BRANCH"

echo "▸ Release $RELEASE_TAG…"
NOTES="docs/release-notes-${RELEASE_TAG#v}.md"
"$GH" release create "$RELEASE_TAG" "$OUT"/* --repo "$REPO" --target "$(git rev-parse HEAD)" --latest \
  --title "MoYu Optimized ${RELEASE_TAG#v}" --notes-file "$NOTES"
echo "✓ https://github.com/$REPO/releases/tag/$RELEASE_TAG"
