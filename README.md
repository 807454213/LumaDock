# Luma Dock

Windows x64 桌面启动栏和透明顶部栏。把常用应用固定在 Dock，通过窗口缩略图切换任务，在顶部栏直接调节音量、亮度、网络和电源模式。

![鼠标从左向右移过 Dock，当前图标放大并显示应用名称，移开后恢复原尺寸](docs/images/dock-hover.gif)

上图演示「流光渐变」图标和悬停放大效果。你可以在「设置 → 外观」调整放大倍数，也可以在「位置与行为」关闭动效。

## 下载免安装版

**[下载 Luma Dock v0.9.0 · Windows x64 ZIP](https://github.com/807454213/LumaDock/releases/download/v0.9.0/LumaDock-0.9.0-win-x64.zip)** · [版本说明与 SHA-256 校验文件](https://github.com/807454213/LumaDock/releases/tag/v0.9.0)

1. 将整个 ZIP 解压到可写目录，保留所有文件和子目录。
2. 双击 `LumaDock.exe` 启动。无需单独安装 Node.js 或 Electron。
3. 点击 Dock 齿轮进入设置。退出时右键单击系统托盘中的 Luma Dock 图标，选择「退出 Luma Dock」。

适用于 Windows 10/11 x64，需系统支持 .NET Framework 4.8。程序尚未签名，Windows 可能显示安全提示。请从本仓库 Releases 下载并核对 SHA-256。免安装版仍将设置保存在 `%APPDATA%\Luma Dock` 下。

## 界面预览

### 在顶部栏直接调节设备

点击控制中心可调亮度和音量。点击音量图标可查看正在播放的设备并切换输出，点击亮度图标可分别调节多台显示器。

<p align="center">
  <img src="docs/images/controls.png" width="32%" alt="控制中心，包含 Wi-Fi、蓝牙、亮度、音量、静音和保持屏幕常亮">
  <img src="docs/images/volume.png" width="32%" alt="声音输出面板，显示正在播放的无线耳机与其他可选输出设备">
  <img src="docs/images/brightness.png" width="32%" alt="多屏亮度面板，三台显示器各有独立的亮度滑杆">
</p>

### 搭配图标，调整顶部栏布局

设备图标和 Dock 图标各有 5 套预设，可以分别选择。拖动顶部栏项目即可排序或跨栏移动，开关用于控制显隐。顶部预览会同步显示调整结果。

<p align="center">
  <img src="docs/images/icons.png" width="49%" alt="图标设置，预览五套设备图标与五套 Dock 应用图标">
  <img src="docs/images/layout.png" width="49%" alt="顶部栏设置，调整图标大小、间距、百分比、日期时间和左右排列">
</p>

以上画面由 v0.8.0 界面录制，应用列表、设备名称和部分读数使用示例数据。

## 日常使用

| 位置 | 可以做什么 |
| --- | --- |
| Dock | 启动应用、切换或最小化窗口、悬停预览、拖动排序、自动隐藏 |
| 顶部栏 | 自定义左右布局、图标大小和间距、百分比、日期格式、星期和秒 |
| 设备面板 | 切换音频输出、分别调节显示器亮度、连接 Wi-Fi 和蓝牙设备 |
| 电池菜单 | 选择工作模式、已有电源计划和自动节电阈值 |
| 外观与行为 | 分别调整顶部栏和 Dock 的透明度、配色、图标预设、停靠位置和开机自启 |

左键点击设备图标打开快捷面板，右键进入对应的 Windows 设置。滚动亮度或音量图标可直接调节数值。

顶部栏会为最大化和贴靠窗口预留空间。手动拉大的前台窗口进入顶部栏区域时，顶部栏会暂时收起。鼠标停在上边缘约 0.4 秒可唤出。关闭顶部栏或退出程序后会释放空间。

更多操作见 [使用指南](docs/usage.md)。

## 从源码运行

GitHub 的「Code → Download ZIP」下载的是源码。若要生成可以直接运行的 Windows 程序，请按下面的步骤编译和打包。

准备 Windows 10/11 x64、Node.js 24、npm、Windows PowerShell 和 .NET Framework 4.8。原生构建脚本调用 Windows 自带的 C# 编译器和系统 WinRT 元数据。首次构建需要联网下载依赖和 Electron 运行时。

在 PowerShell 中执行以下命令。

~~~powershell
git clone https://github.com/807454213/LumaDock.git
cd LumaDock
npm ci
npm run native
npm run build
npm start
~~~

首次启动会从本机可用的 Windows 工具生成快捷方式。点击 Dock 齿轮或托盘图标进入设置，选择「添加快捷方式」即可添加自己的应用。从托盘右键菜单退出。

## 打包与测试

完成上述依赖安装和编译后，运行以下命令。

~~~powershell
npm test
npm run pack
~~~

当前版本的启动文件是 `release/LumaDock-0.9.0/LumaDock.exe`。对外分发可运行 `npm run pack:public` 生成不含个人配置的 `release/LumaDock-0.9.0-win-x64.zip` 和 `.sha256`（建议在无 `personal-icons/` 的干净克隆中执行 `npm run build`）。修改前端后需要再运行 `npm run build`，修改 C# 后需要再运行 `npm run native`。打包前请退出同一输出目录中的运行实例。

`npm test` 覆盖日期时间、硬件控制请求、网络和电源逻辑。以下桌面测试会短暂显示测试窗口或改变工作区，请在可交互的 Windows 桌面上单独运行。

~~~powershell
npm start -- --smoke-test
npx electron scripts/test-workarea.cjs
~~~

界面测试使用临时配置，拦截设备写入，结果保存在 `checks/`。测试结果与本机显示器、设备支持和可用电源计划有关。工作区测试建议先退出正在运行的 Luma Dock。

## 配置与隐私

- 用户设置和固定入口保存在 `%APPDATA%\Luma Dock\dock.json`，异常日志保存在同目录的 `errors.log`。
- 可选导入 MyDock 的本地快捷方式。运行 `powershell -File scripts/import.ps1 -Source "你的 MyDock 目录"`，该目录应包含 `ico.ini`。已有用户设置优先于导入文件。
- `personal.json` 和 `personal-icons/` 仅供本机使用，Git 默认忽略。使用它们打包时，本机路径和图标会进入程序目录。对外分发建议从干净克隆构建。
- 仓库仅包含源码和必要资源，未附带个人配置、应用安装包或测试截图。

## 平台限制

外接显示器调光需要 DDC/CI 支持。蓝牙连接能力和电源选项由系统与设备决定。窗口预览使用 Windows DWM，受保护内容、提权窗口和部分应用可能无法预览或切换。当前版本未做代码签名。

## 源码与第三方资源

基于 Electron、React 和 Liquid Glass UI 构建，使用 C# 辅助程序调用 Windows 系统接口。可独立运行，无需安装 MyDock。

Luma Dock 自有代码采用 [MIT 许可证](LICENSE)，允许使用、修改、分发和商业使用。分发副本或实质性部分时请保留版权声明和许可文本。第三方组件和图标沿用各自的许可。

- `main.cjs` 和 `preload.cjs` 管理窗口、设置和进程通信。
- `src/` 包含 Dock、顶部栏、设备面板及设置界面。
- `native/` 包含窗口、工作区、网络、音频、显示和电源辅助程序。
- `scripts/` 包含构建、导入和测试脚本。

玻璃组件使用 [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass)，授权说明见 [LICENSE-liquid-glass](LICENSE-liquid-glass)。图标来源和许可见 [设备图标](licenses/DeviceIcons.md) 与 [应用图标](licenses/ICON-SOURCES.md)。
