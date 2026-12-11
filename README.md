# Luma Dock

适用于 Windows 10/11 x64 的桌面 Dock 和透明顶部菜单栏，解压即可运行。

![鼠标移过 Dock 时，当前图标放大并显示应用名称](docs/images/dock-hover.gif)

## 下载和使用

**[下载 v0.13.3 免安装版 · Windows x64 ZIP](https://github.com/807454213/LumaDock/releases/download/v0.13.3/LumaDock-0.13.3-win-x64.zip)** · [SHA-256 校验值](https://github.com/807454213/LumaDock/releases/download/v0.13.3/LumaDock-0.13.3-win-x64.zip.sha256) · [全部版本](https://github.com/807454213/LumaDock/releases)

v0.13.3 可从顶部栏的简易播放器打开播放详情。在「设置 → 顶部栏」启用播放器，点击音符或曲名即可查看曲目、艺人和来源，并控制播放。此版也包含常用文件夹双列菜单、全局快捷键和可关闭吸附的顶部栏图标拖动。

**从 v0.10.3 及以上版本升级**，打开「设置 → 位置与行为 → 检查更新」，点击「下载并更新」。软件会校验发行包、自动解压并重启。

**从 v0.10.2 或更早版本升级**，请先从系统托盘退出旧版，再按下列步骤手动升级一次。个人设置会保留。

1. 完整解压 ZIP，保留文件夹内的所有文件。
2. 双击 `LumaDock.exe` 启动，无需单独安装 Node.js 或 Electron。
3. 点击 Dock 齿轮进入设置。要退出程序，右键点击系统托盘里的 Luma Dock 图标，选择「退出 Luma Dock」。

> 程序尚未签名。请从本仓库的 Releases 下载，运行前核对 ZIP 的 SHA-256 校验值。

## 主要功能

- **Dock** 可停靠在底部或侧边，支持固定应用、拖动排序、悬停放大、窗口预览、自动隐藏和开机自启。
- **快捷控制** 可开关移动热点、保持屏幕常亮、截图、打开计算器或显示桌面，也可切换音频输出、分别调节多台显示器的亮度、连接 Wi-Fi 和蓝牙设备、切换电源模式。在亮度或音量图标上滚动鼠标即可调节，右键打开对应的系统设置。

<p align="center">
  <img src="docs/images/controls.png" width="32%" alt="控制中心的网络、亮度和音量快捷操作">
  <img src="docs/images/volume.png" width="32%" alt="查看正在播放的设备并切换音频输出">
  <img src="docs/images/brightness.png" width="32%" alt="分别调节三台显示器的亮度">
</p>

- **顶部菜单栏** 会为最大化和贴靠窗口预留空间。你可以调整透明度、图标样式、大小、间距和顺序，也可以自定义日期和时间格式，或让日期时间居中显示。

<p align="center">
  <img src="docs/images/icons.png" width="49%" alt="设备图标和 Dock 应用图标各有五套预设">
  <img src="docs/images/layout.png" width="49%" alt="顶部栏的图标排列、百分比和日期时间格式设置">
</p>

更多细节见 [使用说明](docs/usage.md)。

## 从源码编译

准备 Windows 10/11 x64、Node.js 24 和 .NET Framework 4.8，在 PowerShell 中运行以下命令。

~~~powershell
git clone https://github.com/807454213/LumaDock.git
cd LumaDock
npm ci
npm run native
npm run build
npm start
~~~

使用 `npm test` 运行测试，`npm run pack` 在本地打包，`npm run pack:public` 生成不含个人配置的公开 ZIP。

## 隐私与开源协议

配置保存在本机的 `%APPDATA%\Luma Dock\dock.json`。

自有代码采用 [MIT 协议](LICENSE)，允许使用、修改和分发。玻璃组件来自 [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass)，图标来源和各自的许可证见 [licenses/](licenses/)。
