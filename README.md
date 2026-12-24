<p align="center"><img src="docs/screenshots/icon.png" width="128" alt="MoYu 图标"></p>

<h1 align="center">MoYu Native · 一方碧潭（纯 Rust 原生架构）</h1>

<p align="center">
彻底抛弃 Chromium / WebView2 / .NET / WebGL2 渲染栈，基于 <b>纯 Rust + wgpu (DX12 / Vulkan / Metal)</b> 从零重构。<br>
<b>100% 零画质损失</b>（完整保留 4K 池底、波动方程涟漪、双层焦散、四季云影、月相星光、16 种鱼与 4 种乌龟），<br>
实现真正意义上的 <b>单进程轻量运行、Windows 真遮挡 0% GPU 休眠与极致省电</b>。
</p>

> 原项目由 **YYTT20261026** 开发（[原始项目](https://github.com/YYTT20261026/moyu)）。本仓库（**KingBright/moyu-optimized**）已全面升级为 **v2.0 纯 Rust 原生路线**，彻底根治原 WebView2 方案在 Windows 上 GPU 居高不下、多进程吃内存、遮挡难彻底休眠的问题，并兼容旧版 `bichi-pond-v1` 锦鲤存档。

![Windows 11 桌面图标后原生 DX12 动态壁纸实拍](docs/screenshots/windows-11-desktop-live.jpg)

| 宣纸矢量悬浮卡片 · 春日晴潭（DX12 实机） | 我的锦鲤 · 手绘花纹与 16 种花色（自研零 egui UI） |
| --- | --- |
| ![春日晴潭与宣纸UI](docs/screenshots/spring-sunny-ui.jpg) | ![我的锦鲤面板](docs/screenshots/fish-panel-ui.jpg) |

| 夏夜满月与水灯萤火 | 秋日细雨荷叶积水与涟漪 |
| --- | --- |
| ![夏夜满月](docs/screenshots/summer-full-moon.jpg) | ![秋日细雨](docs/screenshots/autumn-rain.jpg) |

| 冬日琼雪寒潭 | 四季缩略图与城市实时天气同步 |
| --- | --- |
| ![冬日落雪](docs/screenshots/winter-snow.jpg) | ![四季天气面板](docs/screenshots/autumn-weather-panel.jpg) |

---

## 为什么彻底抛弃 WebView2 / WebGL2？

旧版 Windows 应用本质上是 `.NET 8 + Microsoft Edge WebView2 (Chromium 多进程) + ANGLE (GL→DX 翻译层) + 透明/合成窗口`，即使调低帧率，Chromium 合成器、ANGLE 驱动与 DWM 跨进程纹理拷贝仍会导致核显持续拉高频率和功耗。

**MoYu Native v2.0** 的底层变革：

| 维度 | 旧版（WebView2 + WebGL2 + .NET） | 新版（纯 Rust + wgpu 原生 DX12/Metal） |
| --- | --- | --- |
| 进程架构 | 4–6 个进程（`.NET` + `msedgewebview2` 浏览器/GPU/渲染进程） | **单进程纯原生二进制**（零 WebView2、零 .NET、零 C 依赖） |
| 可执行文件体积 | 安装包 + WebView2 运行时依赖（> 150 MB 运行时） | **Windows 11 MB / macOS 7.8 MB**，解压即用 |
| 渲染管线 | JS → WebGL2 → ANGLE → D3D11 → Chromium Viz → DWM | **Rust → wgpu → 原生 DX12 (Flip Model) / Metal** 直出，0 翻译层 |
| UI 界面引擎 | Chromium DOM / CSS 全套布局引擎 | **自研宣纸矢量 UI（`cosmic-text` + `tiny-skia`）**，脏矩形按需光栅化，静止时 **0% CPU** |
| 遮挡检测 | 仅检查前台单一窗口，分屏/多屏/小窗置顶时极易漏检 | **Win32 Z-Order 二维矩形减法真遮挡引擎**（`DWMWA_EXTENDED_FRAME_BOUNDS` + `DWMWA_CLOAKED` + `SHQueryUserNotificationState`），全覆盖时 **GPU 0.00%** |
| 音频功耗 | Web Audio 音频上下文常驻 | 纯 Rust WAV 解码 + 过程合成，静音或遮挡时彻底销毁 `cpal` 音频流（**0 线程、0% CPU**） |

---

## 真实硬件实测数据

### 1. Windows 11 真机实测（AMD Ryzen AI MAX+ 395 / Radeon 8060S 集显，原生 DX12）

| 测试场景 | 实测指标 |
| --- | --- |
| **1920×1080 离屏全画质基准** | 涟漪活跃 `mean 0.49 ms (p50 0.45 ms)` · 平静休眠 `p50 0.42 ms`（30 FPS 占空比 **1.4%**，24 FPS **1.2%**） |
| **3840×2160 真 4K 离屏全画质基准** | 平静休眠 `mean 1.07 ms (p50 1.04 ms, p95 1.16 ms)`（30 FPS 占空比 **3.2%**，24 FPS **2.6%**） |
| **桌面壁纸模式 · 桌面完全露出（30 FPS）** | 任务管理器 GPU 3D 引擎 **`2.47% – 2.78%`** · CPU **`0.12%`** · 内存工作集 **`118.7 MB`** · 专享显存 **`179 MB`** |
| **桌面壁纸模式 · 被任意最大化窗口遮挡** | 任务管理器 GPU 3D 引擎 **`0.00%`** · CPU **`0.01%`**（每 500ms 轻扫一次窗口区域） |

### 2. macOS 实机实测（Apple M2 Max，原生 Metal）

| 测试场景 | 实测指标 |
| --- | --- |
| **互动窗口模式 · 30 FPS 实时运行** | CPU **`3.8%–5.4%` 单核（整机 ~0.4%）** · RSS **`171 MB`** · Energy Impact **`3.8–5.4`** |
| **窗口隐藏 / 最小化 / 被全屏遮挡** | CPU **`0.0%`** · GPU **`0.0%`** · Energy Impact **`0.0`** |

> 注：对于老旧轻薄本核显（如 Intel UHD 630 / Iris Xe，算力约为 Radeon 8060S 的 1/5），预计 1080p 桌面露出时 30 FPS 约 6%–8% GPU、切换「极省电 · 24 FPS」约 4%–6% GPU，窗口遮挡后同样稳定降至 **0.00%**。

---

## 零画质损失的底层节能设计

所有节能优化均在 **数学等价或人眼不可察觉的渲染管线层面** 完成，不删减任何视觉特效：

1. **波动方程自动休眠**：点击、投喂、雨滴或鱼尾产生水波时以 90 Hz 步进 `Rg16Float` 波动方程；无新扰动 7.5 秒（振幅 `< 1e-7`）后自动跳过全部涟漪与水面高度采样 Pass。
2. **焦散无 `sin` 哈希 + 干岸 mip-2 剪枝**：双层 Voronoi 焦散在 3×3 单元内使用 Dave Hoskins 无三角函数 2D 哈希，并借助 `float_mask` mip-2 保守剪枝跳过实心岸边与石块区域（节省约 30% 焦散 ALU，水岸边界零伪影）。
3. **干岸/水面双向早退 & 进水口区域剪枝**：`fs_bed`、`fs_surface`、`fs_final` 对纯水面跳过 4K 干岸采样、对纯干岸跳过折射与水面采样、对非左侧进水口（占屏约 94%）跳过 11 次纹理采样与 4 次 `sin()`。
4. **单次 Pass 合并 + 零堆分配 + 零描述符分配**：
   - 所有水面以上图层（浮叶、水面、植物影/植物、空中影/蝶蜻、发光体、矢量 UI）全部合并在 **1 个最终 `RenderPass`** 内完成；
   - `BindGroup` 按 `(cloud_mode, caustic_active, shadow_active)` 状态缓存，稳态 **每帧 0 次描述符创建**；
   - 8 组精灵 Uniform 打包为单次连续 `queue.write_buffer` 上传；晴天阴影仅生成 1 级 `R8Unorm` Mip；
   - 取消每帧 `SceneFrame::clone()`，消除每帧数百次 `String` 堆分配；
   - 取消常驻 16 MB CPU 图集副本，Swapchain 使用 `desired_maximum_frame_latency = 1` 降低显存占用。
5. **Windows DX12 Flip Model 优先**：Windows 默认优先选择 `LowPower` 适配器 + `DX12`（零 `WS_EX_LAYERED` 拷贝，相比 Vulkan 在 4K 下快 26%），完全不加载旧版 OpenGL/WGL 驱动。

---

## 完整视觉与交互功能

- **四季 4K 原画池塘**：春（桃源碧潭）、夏（莲影荷风）、秋（霜叶浮波）、冬（琼雪寒潭），实时提取水面浮叶/荷花/出水石块独立遮罩与随波摇曳。
- **物理与生态仿真**：24 尾初始锦鲤（支持最多 60 尾、16 种锦鲤/金鱼/青鳉/孔雀鱼花色）、自由手绘鱼身花纹、脊柱游动与结伴避让、投喂追食与排行榜、4 种乌龟（定时换气/划水）、溪蟹/相手蟹、四季蝴蝶与蜻蜓、夏夜萤火虫与漂浮水灯。
- **全天象与真实月相**：晴日、多云（12 Hz 飘移云影）、细雨（荷叶积水珠与水洼涟漪、雨雾、闪电雷声）、落雪（荷叶/石块积雪融化）、实时真实月相与星空倒影、Open-Meteo 城市实时天气同步。
- **自研宣纸矢量 UI（零 egui）**：基于 `cosmic-text`（自动匹配系统宋体/苹方/微软雅黑）与 `tiny-skia` 打造半透明宣纸质感卡片、平滑折叠胶囊、1.5px 定制矢量图标、实时鱼体预览手绘板与四季实景缩略图。
- **Windows 壁纸 + 托盘无缝协作**：默认双击启动即嵌入 Windows 10 / 11（含 24H2 `Progman` 架构）桌面图标后方；桌面直点投喂/惊鱼；托盘菜单可秒切四季、天气、夜色、60/30/24 帧、声音、开机自启，点击「我的锦鲤 / 天气 / 设置」自动唤起独立高响应互动窗口并 0.6 秒内热同步回桌面壁纸。

---

## 工作区架构

```text
.
├── Cargo.toml                 # Rust Workspace（8 个独立纯 Rust Crate）
├── crates/
│   ├── moyu-core/             # 鱼群脊柱物理、四季水域 SDF、16 种鱼/4 种龟基因、bichi-pond-v1 存档兼容
│   ├── moyu-art/              # 程序化鱼体/鱼鳍/乌龟/螃蟹/蝶蜻/浮叶渲染、2048² 图集与 float_mask
│   ├── moyu-scene/            # 四季光照天气、真实月相、雷电萤火虫、雨雪粒子与场景命令缓冲
│   ├── moyu-render/           # 14 条 wgpu/WGSL 渲染管线、零损失节能调度与离屏基准/截图引擎
│   ├── moyu-audio/            # 纯 Rust RIFF WAV 解码、过程合成音效与零闲置 cpal 音频引擎
│   ├── moyu-ui/               # 自研宣纸矢量 UI（cosmic-text + tiny-skia）与 Open-Meteo 天气同步
│   ├── moyu-desktop/          # Windows (DX12+WorkerW/Progman+真遮挡) / macOS (Metal) / Linux 桌面宿主与托盘
│   └── moyu-web/              # WASM32 + WebGPU / WebGL2 浏览器宿主
├── assets/                    # 权威 4K 四季无损池底 PNG、漂浮花叶与自然录音 WAV
├── scripts/build-native.sh    # 一键测试 / 编译 macOS / 交叉编译 Windows / 校验 Web / 基准测试脚本
└── docs/                      # 截图、物种与历史更新说明
```

---

## 快速构建与运行

需要 Rust 工具链（`rustup`）。项目已内置一键构建脚本 `scripts/build-native.sh`：

```bash
# 运行全部单元测试
./scripts/build-native.sh test

# 编译并打包 macOS 原生版本（dist-native/MoYu-Native-macOS-arm64/）
./scripts/build-native.sh macos

# 编译并打包 Windows x64 绿色便携版（dist-native/MoYu-Native-Windows-x64.zip）
# 支持在 Windows 本机直接编译，或在 macOS/Linux 上通过 cargo-xwin + LLVM 零 Docker 零 Zig 交叉编译
./scripts/build-native.sh windows

# 校验 Web WASM32 目标
./scripts/build-native.sh web

# 一次性执行全部（测试 + macOS + Windows + Web）
./scripts/build-native.sh all

# 运行 1920x1080 离屏原生 GPU 性能与休眠基准测试
./scripts/build-native.sh benchmark
```

### 命令行参数

```bash
moyu                   # 默认启动（Windows 进入桌面壁纸模式，macOS/Linux 进入互动窗口模式）
moyu --wallpaper       # 强制桌面壁纸模式（含真遮挡 0% GPU 休眠）
moyu --window          # 强制独立互动窗口模式（含完整宣纸矢量面板与手绘）
moyu --benchmark 120 1920 1080   # 运行原生 GPU 基准测试（输出活跃/平静毫秒数与占空比）
moyu --screenshot ./shots        # 离屏导出 6 张四季/天气/夜景/UI 验收截图
```

### 在 macOS 上交叉编译 Windows x64 依赖

```bash
rustup target add x86_64-pc-windows-msvc
brew install llvm
cargo install --locked cargo-xwin
./scripts/build-native.sh windows
```

---

## 致谢与素材声明

- 原始创意与艺术设定源自 [YYTT20261026/moyu](https://github.com/YYTT20261026/moyu)。
- 四季池塘 4K 底图标注见 [assets/ARTWORK.md](assets/ARTWORK.md)，自然录音来源与授权见 [assets/audio/SOURCES.md](assets/audio/SOURCES.md)。
- 实时城市天气由 [Open-Meteo](https://open-meteo.com/) 提供。
