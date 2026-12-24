#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist-native"

# Ensure Homebrew LLVM and Cargo bin are in PATH on macOS
for p in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin /opt/homebrew/bin "$HOME/.cargo/bin"; do
  if [[ -d "$p" && ":$PATH:" != *":$p:"* ]]; then
    export PATH="$p:$PATH"
  fi
done

# Automatically enable local proxy on 8228 if reachable and proxy not set
if [[ -z "${https_proxy:-}" ]] && command -v nc >/dev/null 2>&1 && nc -z 127.0.0.1 8228 >/dev/null 2>&1; then
  export http_proxy="http://127.0.0.1:8228"
  export https_proxy="http://127.0.0.1:8228"
fi

TARGET_DIR="$(cd "$ROOT_DIR" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

package_assets() {
  local target_dir="$1"
  mkdir -p "$target_dir/assets/audio"
  for f in pond-runtime.png pond-summer-runtime.png pond-autumn-runtime.png pond-winter-runtime.png \
           pond-spring-thumb.jpg pond-summer-thumb.jpg pond-autumn-thumb.jpg pond-winter-thumb.jpg \
           lotus-original.png drifting-flora.png drifting-flora.json app-icon.png app-icon.ico; do
    if [[ -f "$ROOT_DIR/assets/$f" ]]; then
      cp -f "$ROOT_DIR/assets/$f" "$target_dir/assets/"
    fi
  done
  cp -f "$ROOT_DIR/assets/audio/"*.wav "$target_dir/assets/audio/"
}

build_macos() {
  echo "==> [macOS] Building native Metal release binary..."
  (cd "$ROOT_DIR" && cargo build -p moyu-desktop --release)
  local bin_path="$TARGET_DIR/release/moyu"
  [[ -f "$bin_path" ]] || { echo "ERROR: $bin_path not found" >&2; exit 1; }
  local out="$DIST_DIR/MoYu-Native-macOS-arm64"
  rm -rf "$out"
  mkdir -p "$out"
  cp -f "$bin_path" "$out/moyu"
  chmod +x "$out/moyu"
  package_assets "$out"
  echo "==> [macOS] Packaged: $out/moyu ($(du -sh "$out/moyu" | awk '{print $1}'))"
}

build_windows_check() {
  echo "==> [Windows x64] Checking pure-Rust Win32/DX12 target..."
  (cd "$ROOT_DIR" && cargo check -p moyu-desktop --target x86_64-pc-windows-msvc)
  echo "==> [Windows x64] Check passed (0 errors)."
}

build_windows() {
  echo "==> [Windows x64] Building native DX12/Vulkan release binary (zero Docker, zero Zig)..."
  local bin_path=""
  if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
    (cd "$ROOT_DIR" && cargo build -p moyu-desktop --release)
    bin_path="$TARGET_DIR/release/moyu.exe"
  elif command -v cargo-xwin >/dev/null 2>&1 && command -v lld-link >/dev/null 2>&1; then
    export XWIN_ACCEPT_LICENSE=yes
    export XWIN_ARCH=x86_64
    if [[ "$(uname -s)" == "Darwin" ]]; then
      export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/Library/Caches/cargo-xwin}"
    else
      export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/cargo-xwin}"
    fi
    (cd "$ROOT_DIR" && cargo xwin build --release -p moyu-desktop --target x86_64-pc-windows-msvc --xwin-sdk-version 10.0.22621)
    bin_path="$TARGET_DIR/x86_64-pc-windows-msvc/release/moyu.exe"
  else
    echo "ERROR: Install cargo-xwin + LLVM (lld-link) on macOS/Linux, or build natively on Windows." >&2
    exit 1
  fi
  [[ -f "$bin_path" ]] || { echo "ERROR: $bin_path not found" >&2; exit 1; }

  local out="$DIST_DIR/MoYu-Native-Windows-x64"
  rm -rf "$out"
  mkdir -p "$out"
  cp -f "$bin_path" "$out/MoYu.exe"
  package_assets "$out"

  cat > "$out/Start-Wallpaper.bat" << 'EOF'
@echo off
cd /d "%~dp0"
start "" "%~dp0MoYu.exe" --wallpaper
EOF
  cat > "$out/Start-Window.bat" << 'EOF'
@echo off
cd /d "%~dp0"
start "" "%~dp0MoYu.exe" --window
EOF
  cat > "$out/Benchmark.bat" << 'EOF'
@echo off
cd /d "%~dp0"
"%~dp0MoYu.exe" --benchmark 120 1920 1080 > "%~dp0benchmark-result.txt" 2>&1
type "%~dp0benchmark-result.txt"
pause
EOF
  python3 - "$out/README-Windows.txt" << 'PY'
import sys
text = """MoYu Native · 一方碧潭（纯 Rust + DX12 原生极省电版）
========================================================

1. 绿色免安装，无需 WebView2 / Edge / .NET 运行时，解压整个文件夹后即可使用。
2. 直接双击 MoYu.exe（或 Start-Wallpaper.bat）即可在桌面图标后方运行动态锦鲤池塘。
   - 点击桌面空白处即可投喂鱼食 / 泛起涟漪，双击惊散鱼群。
   - 右键点击任务栏右下角托盘鱼图标，可随时切换：
     * 我的锦鲤（换花色 / 手绘花纹 / 起名，自动实时同步到桌面壁纸）
     * 池塘天气与四季（春夏秋冬 / 晴多云雨雪 / 月下观鱼 / 城市实时天气）
     * 节能帧率（细腻 60 FPS / 均衡 30 FPS / 极省电 24 FPS，画质 100% 零缩水）
     * 开启/关闭池畔原声、开机自动启动、暂停/退出
3. 想在独立窗口里近距离赏鱼/手绘，可双击 Start-Window.bat。
4. 省电机制：
   - 任意全屏或最大化窗口遮挡桌面时，自动进入真遮挡休眠（GPU 0%、CPU ~0%、音频零占用）。
   - 水面平静 7.5 秒后自动暂停波动方程计算，晴天/阴天自动跳过云影通道。
   - 默认优先使用原生 DirectX 12（低功耗核显适配）+ DWM Flip Model 零拷贝呈现。
"""
with open(sys.argv[1], "wb") as f:
    f.write(b"\xef\xbb\xbf" + text.replace("\n", "\r\n").encode("utf-8"))
PY

  local zip_path="$DIST_DIR/MoYu-Native-Windows-x64.zip"
  rm -f "$zip_path"
  python3 - "$DIST_DIR" "$zip_path" << 'PY'
import os, sys, zipfile
root = sys.argv[1]
zip_path = sys.argv[2]
base = os.path.join(root, "MoYu-Native-Windows-x64")
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
    for dirpath, _, filenames in os.walk(base):
        for fn in sorted(filenames):
            full = os.path.join(dirpath, fn)
            rel = os.path.relpath(full, root)
            zf.write(full, rel)
PY
  echo "==> [Windows x64] Packaged: $zip_path ($(du -sh "$zip_path" | awk '{print $1}'))"
  echo "==> [Windows x64] Binary : $out/MoYu.exe ($(du -sh "$out/MoYu.exe" | awk '{print $1}'))"
}

build_web() {
  echo "==> [Web WASM32] Checking wasm32-unknown-unknown target..."
  (cd "$ROOT_DIR" && cargo check -p moyu-web --target wasm32-unknown-unknown)
  echo "==> [Web WASM32] Verified cleanly."
}

run_tests() {
  echo "==> [Test] Running workspace tests..."
  (cd "$ROOT_DIR" && cargo test --workspace)
}

run_bench() {
  build_macos
  "$DIST_DIR/MoYu-Native-macOS-arm64/moyu" --benchmark 120 1920 1080
}

run_shots() {
  build_macos
  local shot_dir="${2:-$DIST_DIR/screenshots}"
  "$DIST_DIR/MoYu-Native-macOS-arm64/moyu" --screenshot "$shot_dir"
}

CMD="${1:-all}"
case "$CMD" in
  macos) build_macos ;;
  windows) build_windows ;;
  windows-check) build_windows_check ;;
  web) build_web ;;
  test) run_tests ;;
  benchmark) run_bench ;;
  screenshot) run_shots "$@" ;;
  all)
    run_tests
    build_macos
    build_windows
    build_web
    ;;
  *)
    echo "Usage: $0 [all|macos|windows|windows-check|web|test|benchmark|screenshot [dir]]"
    exit 1
    ;;
esac
