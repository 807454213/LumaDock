# Luma Dock · 超低内存 Rust 试验版

这个独立分支是 Windows x64 的 Rust 原生重构：使用 Direct2D、DirectWrite 和 DirectComposition，不依赖 WebView2 或 Electron 运行。**本分支不是稳定版。** 同样标记为 `0.17.5` 的[旧版稳定发行](https://github.com/807454213/LumaDock/releases/tag/v0.17.5)保留原有下载和界面，默认分支不变。

## 为什么选择这一版？

- **内存优先**：默认绘制仍使用 GPU。可在「偏好设置 → 通用 → 低内存绘制」开启 WARP 软件光栅化，随后重启应用，在相同场景下比较内存和帧率。高分辨率或不同驱动上的结果可能不同。
- **界面取舍**：新版没有旧版完整的液态玻璃、实时背景折射及部分细节和动效，视觉效果可能不如旧版。更看重旧版界面质感或日常稳定性，建议继续用旧版，不必切换。
- **已知问题**：本快照曾在真实桌面出现顶部栏和 Dock 无响应。问题尚未在本分支修复，不建议作为唯一或默认安装；独立修复不会混入这一版。

## 内存参考（MiB）

Windows 10 x64、1080p/60 Hz，隔离桌面；约每 500 ms 采样，对应用及其子进程求和后取中位数。每格为「专用工作集 / 专用提交内存」；不含共享内存、桌面合成器或独立显存。这是单机实测参考，不保证其他环境表现。

| 空闲场景 | 默认 GPU | WARP 低内存绘制 |
| --- | ---: | ---: |
| 顶部栏和 Dock 全透明 | 19.27 / 64.03 | 10.52 / 18.33 |
| 玻璃材质 | 22.00 / 70.29 | 13.62 / 22.77 |

## 构建与复测

需要 Windows x64、Rust 1.88+、Node.js 和能构建 Windows 原生助手的 .NET Framework 工具。在隔离测试环境运行：

```powershell
npm.cmd run test:rust
npm.cmd run smoke -- --warp --flat
npm.cmd run bench -- --music --warp
npm.cmd run pack:public
```

测试脚本见 [scripts/measure-desktop.ps1](scripts/measure-desktop.ps1)。`--flat` 只设置两个底板透明，可用于公开配置的近似复测；上表全透明数据来自一份测试配置，结果不要求逐字复现。用独立进程分别测量两种绘制模式，避免显卡缓存污染结果。公共构建不会打包用户配置、私人图标、测试数据或调试入口。
