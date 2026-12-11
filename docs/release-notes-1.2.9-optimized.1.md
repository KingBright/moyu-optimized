# MoYu 1.2.9 优化版 1

原项目由 **YYTT20261026** 开发。这个版本由 **KingBright** 在上游 1.2.9 的基础上制作，保留原有素材署名。[原始项目](https://github.com/YYTT20261026/moyu) · [上游基线 edfaa7a](https://github.com/YYTT20261026/moyu/tree/edfaa7ae24979a965f84b442f0f88e0e6c426e26)

Windows 首次启动默认选择「极省电 · 12 帧」。24 条鱼持续游动，可以点击投喂。已有存档沿用原画质，随时可在「设置 → 画面品质」切换到 30 或 60 帧。

| 实测指标 | 细腻档 | 极省电档 |
| --- | ---: | ---: |
| 720p 晴天实际帧率 | 59.96 FPS | 11.96–12.01 FPS |
| 720p WebGL 纹理占用，按申请的纹理格式和尺寸计算 | 81.13 MiB | 26.65 MiB |
| 1080p 雨天每帧 GPU 耗时中位数 | 4.01 ms | 1.30 ms |

数据来自 Apple M2 Max 上的 Chromium。浏览器 CPU 限速 4 倍时，1080p 雨天的 WebGL 和 Canvas 2D 都达到 12 FPS。Windows 安装器已交叉编译，并校验其内嵌文件与便携版逐字节一致。Windows 实机帧率和整机功耗仍需在对应设备上测量。

同一高画质下，这个版本还将 720p 晴天启动后的 JS 帧回调中位数从上游的 1.50 ms 降至 0.60 ms，底图及遮罩从 158.20 MiB 降至 39.55 MiB。全套 215 项自动化测试通过 214 项，冬季拼图绘制次数的断言在上游基线同样失败。

## 下载与运行

- Windows 安装版使用 `Windows.exe`，便携版解压 `Windows.zip` 后运行 `BichiPond.exe`。两者都需要 Microsoft Edge WebView2 运行时。
- Apple 芯片 Mac 使用 `macOS-arm64.dmg`，将应用拖入「应用程序」。构建采用临时签名，未经 Apple 公证。
- 网页版解压 `Web.zip` 后打开 `index.html`，也可将该文件夹导入 Wallpaper Engine。
- 同页的 `SHA256SUMS.txt` 包含以上四个包的 SHA-256 校验值。
