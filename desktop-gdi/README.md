# Luma Dock · 混合渲染与进程内设备服务

这个目录以 GDI+ 和分层窗口呈现桌面，用 Direct2D 软件渲染与 DirectWrite 生成可复用的光影和文字。这是 v0.21.0 默认的 Windows x64 工程。旧 DirectComposition 实验工程留在独立试验分支。

## 节日与面板回归

节日名称与放假调休分别查询。维护者可用 `node scripts/generate-festivals.cjs <lunar.js 路径>` 和 lunar-javascript 1.7.9 重建 1900 至 2199 年的传统节日表。国务院办公厅公布下一年度安排后，按公历年更新 `src/model/holidays/schedule.rs`，注意跨年连休和前一年 12 月的补班。运行时无需日历依赖或网络请求。

日历和天气详情共用预报请求与缓存。七日预报和单日逐时详情分别由 `src/ui/scenic.rs` 和 `src/ui/scenic/hourly.rs` 绘制。隔离验证时使用 `--benchmark --weather-check` 检查详情页、返回、城市搜索和关闭。追加 `--weather-rain` 或 `--weather-night` 可复查雨天或夜间布局。

在隔离测试桌面用验证构建运行 `--benchmark --holiday-check`，检查节日、连休、补班、双节与七天天气。面板控件共用 `src/ui/buttons.rs`，`ui::buttons::tests` 覆盖窄屏、不同缩放比例和点击范围。

## 顶部栏面板开关回归

在隔离桌面运行验证构建并传入 `--benchmark --bar-toggle-check`，检查 Win32 鼠标激活、同按钮收起、跨按钮切换、控制中心子页、偏好设置窗口和空白处关闭。

## Dock 自动隐藏回归

用启用了 `verification` 的构建在隔离测试桌面运行 `--benchmark --dock-hide-check`。该场景模拟从边缘唤醒、悬停图标、移到空白处，再收到由窗口区域变化触发的鼠标移动消息。检查 Dock 保持隐藏，并验证两次指针采样之间短暂触碰边缘仍能唤醒。

## 灵动岛联动验证

`app/island.rs` 只向顶部栏传递设备摘要和下载大小。后台不扫描附近蓝牙设备，热插拔、音频端点和现有无线状态刷新共用合并读取。下载目录用系统变更通知唤醒短任务，监听失效后以 5 秒到 2 分钟的间隔重试，关闭动态状态后释放监听并取消重试。手势与活动优先级在 `ui/island.rs`。验证构建使用 `--benchmark --fixes-check` 在隔离配置下检查重复选择、天气重试及下载监听恢复，使用 `--benchmark --island-check` 在隔离配置下检查交互，使用 `--benchmark --island-benchmark` 采集连续展开收起的帧间隔。请勿在日常使用配置上运行验证。

## 构建和验证

安装版与免安装版由同一份文件生成。执行 `npm.cmd run pack:public` 后，使用 Inno Setup 7.1.1 的 `ISCC.exe`（可用环境变量 `ISCC` 指定路径）执行 `npm.cmd run pack:setup`。在未安装此安装版的独立测试账户中可用 PowerShell 7 运行 `npm.cmd run test:setup`。目录不是默认的 `release/rust-版本号` 时，两条 setup 命令均可追加 `-- "目录路径"`。

本机签名构建需要在两条打包命令中同时设置 `LUMA_SIGN_CERT`（当前用户个人证书库中代码签名证书的 SHA-1 选择指纹）与 `LUMA_SIGNTOOL`（Windows SDK 的 SignTool 绝对路径）。文件及 RFC 3161 时间戳采用 SHA-256。私钥不放入源码或包内。未配置签名的开发构建不含签名。

隔离桌面的 `--smoke-test --recovery-check` 依次检查设置窗口移动后重绘、丢失鼠标捕获和临时绘制失败后的恢复。故障注入只在验证构建生效。

在项目根目录、已配置 x64 Rust 工具链和本地依赖缓存的 Windows 终端中运行以下命令。生成便携目录需要 Node.js 及原有的兼容程序和升级器。如果这些程序缺失，请先使用仓库现有的 `npm.cmd run native` 构建。

```powershell
cargo test --manifest-path desktop-gdi/Cargo.toml --locked --offline --features verification
cargo test --manifest-path desktop-gdi/Cargo.toml --locked --offline --features verification system_readback -- --ignored --test-threads=1
node.exe desktop-gdi/build-local.cjs
```

第二条命令适用于有桌面会话的机器。它只读取本机设备和音频状态，并与旧助手的结果对照。系统的设备访问权限仍然有效。无须为测试修改网络、音量或电源计划。最后一条命令生成新的本地便携目录并检查完整性，不会切换运行中的实例。使用本地打包模式时会沿用仓库已有的个人预设，请勿对外分发个人便携包。

## 代码位置

- `src/services/devices/` 按设备类型拆分音频、亮度、热点、电源、Wi-Fi 和蓝牙。设备请求在工作线程处理，音量快捷操作和无线权限请求保留独立队列。麦克风只在收到电平请求后打开采样，离开输入页或失效时释放。
- `src/services/pipes.rs` 保留请求序号、超时和退出保护。超时后旧线程的返回值不能完成新一代请求，未结束的同类故障线程会阻止重复创建。已交给系统的写操作不会自动重放。
- `src/services/cloud.rs` 在系统媒体时间轴不完整时按需读取网易云进度。调用前验证进程、曲目和进度控件。只在详情页有需要时读取本地播放队列。
- `src/platform/shell.rs` 和 `src/app/utilities.rs` 使用 Windows 本机接口执行清空回收站及睡眠。原确认步骤和测试拦截保留。
- `src/ui/` 对动画和连续指针输入使用相同的帧时间基准。小幅调度延迟不会持续累加，暂停或长阻塞后重新定时，不连续补画。沿用 GDI+ 的抗锯齿、插值和透明度设置。

本地包保留旧版安装校验需要的兼容程序。运行时默认使用 Rust 服务，初始化不可用时可在接收请求前回退。可用 `--compat-helpers` 手动对照旧通道。更新器只在更新安装阶段独立运行，因为它需要等主程序退出后替换文件并处理失败回退。不要在程序运行时覆盖安装目录。

## GDI+ 玻璃界面

在「偏好设置 → 通用」里选择深海、珍珠或墨黑，顶部栏与底部 Dock 各有独立的不透明度滑块。深海主题的参考值为顶部栏 28%、Dock 48%。设为零会跳过该底板和边缘的绘制，图标和灵动岛仍可操作。灵动岛的外观、图标与排列页的 Dock 图标包均可预览。已有的透明度、位置和偏好会继续使用。

- `src/ui/material.rs` 根据圆角法线计算边缘的明暗和聚光，保持四角尺寸，仅拉伸直边。高光来自程序生成的小贴图，不读取桌面或其他应用的画面。每个窗口最多缓存 12 张边缘贴图，总像素缓冲区不超过 96 KiB。原生对象、字体和窗口本身另计。
- `src/ui/canvas.rs` 使用预乘透明度、GDI+ 和分层窗口。顶部栏按实际字体测量文字，封面按窗口只保留当前曲目的一张。设置页和实际控制按钮复用同一组图标绘制函数。
- 控制中心的电池与应用偏好设置入口在右上角。网络图标切换状态，名称打开详情。音量标题打开声音与麦克风面板，控件与拖动命中范围共用滑块行程。

## 混合渲染

- `src/ui/studio.rs` 在 UI 线程上用 Direct2D 的 WIC 位图目标绘制材质和 DirectWrite 字形。GDI+ 将这些预乘透明度图层和应用图标合成到窗口位图，最后通过 `UpdateLayeredWindow` 显示。无需 WebView2、D3D 交换链或 DirectComposition 提交。Direct2D 图层创建失败时保留相应的 GDI+ 绘制路径。
- 共享缓存按最近使用顺序淘汰图层，图层像素合计最多 2 MiB，空白面板底板另有 2 MiB 上限。最后一个面板关闭 8 秒后释放空白底板与 WIC 绘图临时位图，保留字体、图标与光照。文字仅缓存非透明内容的包围盒，按原像素位置绘制。顶部栏在现有位图内复用底板，图标与文字独立绘制。窗口、字形格式、绘图临时缓冲等在此之外。最后一个窗口释放时清理共享绘制资源。滑块仅折射自身窗口内的轨道像素。
- 选择「偏好设置 → 图标与排列 → 流光渐变」可启用彩色图标。自定义图标优先显示。修改项目中的 `src/icons/brands.jsx` 后，执行 `pwsh -STA -File desktop-gdi/prepare-marks.ps1` 可重新生成图标遮罩和别名。图标来源见 [ICON-SOURCES.md](../licenses/ICON-SOURCES.md)。本机打包需保留安装目录 `resources/app/personal-icons` 中与设置匹配的图标，个人文件不随公共包分发。
- 验证构建在隔离桌面上可运行 `--benchmark --motion-check --capture-motion`。此模式记录 50 帧 Dock 动画，计时基准单独执行。

## 基准

启用 `verification` 特性后，通过仓库的 `scripts/TestDesktop.cs` 隔离测试桌面及配置。设备场景使用 `--benchmark --device-benchmark`，启动后依次检查控制中心、音量和电池，关闭后分别采样 30 秒及 46 秒时的进程树。帧时间场景沿用 `--dock-benchmark` 和 `--drag-benchmark`。验证入口不编入正式便携程序。
