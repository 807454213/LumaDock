# Luma Dock

适用于 Windows 10/11 x64 的桌面 Dock 和透明顶部菜单栏，解压即可运行。

![鼠标移过 Dock 时，当前图标放大并显示应用名称](docs/images/dock-hover.gif)

## 下载和使用

**[下载 v0.15.6 免安装版 · Windows x64 ZIP](https://github.com/807454213/LumaDock/releases/download/v0.15.6/LumaDock-0.15.6-win-x64.zip)** · [SHA-256 校验值](https://github.com/807454213/LumaDock/releases/download/v0.15.6/LumaDock-0.15.6-win-x64.zip.sha256) · [全部版本](https://github.com/807454213/LumaDock/releases)

**[v0.15.6 更新说明](https://github.com/807454213/LumaDock/releases/tag/v0.15.6)** · 更新时可同时查看已下载大小、安装包总大小、下载速度和预计剩余时间。暂停后仍能看到已保存的进度。

**从 v0.10.3 及以上版本升级**，打开「设置 → 位置与行为 → 检查更新」，点击「下载并更新」。软件会校验发行包、自动解压并重启。安装 v0.15.6 后，下次在软件内更新时即可看到已下载大小和总大小。

**从 v0.10.2 或更早版本升级**，请先从系统托盘退出旧版，再按下列步骤手动升级一次。个人设置会保留。

1. 完整解压 ZIP，保留文件夹内的所有文件。
2. 双击 `LumaDock.exe` 启动，无需单独安装 Node.js 或 Electron。
3. 点击 Dock 齿轮进入设置。要退出程序，右键点击系统托盘里的 Luma Dock 图标，选择「退出 Luma Dock」。

> 程序尚未签名。请从本仓库的 Releases 下载，运行前核对 ZIP 的 SHA-256 校验值。

## v0.16.0 源码版新功能

- **文件暂存架** 把文件或文件夹拖到顶部栏，或点击叠层图标添加。单击项目可多选，再从选中项拖到目标窗口。暂存架只在本地保存路径，不复制内容，也不在后台监视文件。清空只会移除路径，原文件移动后需要重新添加。
- **应用音量与麦克风** 在「声音输出」点击扬声器进入「独立应用音量」，可调整总输出和各应用的音量，点击对应扬声器可静音。切到「麦克风输入」，再点已选麦克风或当前页签可切换静音。静音或离开输入页会停止电平采样。
- **快捷电源菜单** 点击左上角图标可关机、重启、睡眠、锁屏，或设置 1 至 1440 分钟后关机。再次打开菜单可取消。退出、更新 Luma Dock 或睡眠期间错过计划时间都会取消定时。
- **通知中心** 顶部栏左侧铃铛打开 Windows 通知中心。「显示桌面」仍在控制中心里。
- **应用分组** 把已固定的应用拖到另一枚固定图标中央，或右键选择「加入或创建分组」。拖到图标边缘可以排序。点击分组可启动应用、重命名或解散分组。悬停在组内图标上点击 × 即可移回 Dock。
- **回收站** 点击 Dock 末端的回收站查看项目数和占用空间，右键可直接打开系统回收站。拖入文件或清空前需要确认。清空会永久删除回收站中的所有项目。

## 主要功能

- **Dock** 可停靠在底部或侧边，支持固定应用、拖动排序、悬停放大、窗口预览、自动隐藏和开机自启。
- **简易播放器** 可在「设置 → 顶部栏」中开启。点击顶部栏曲名查看专辑封面和播放进度，支持跳转的曲目可拖动进度条。使用网易云音乐 Windows 3.x 时，请先让主窗口加载播放栏。
- **快捷控制** 可开关移动热点、保持屏幕常亮、截图、打开计算器、显示桌面或一键打开 Windows 设置，也可分别调节多台显示器的亮度、连接 Wi-Fi 和蓝牙设备、切换电源模式。在亮度或音量图标上滚动鼠标即可调节，右键打开对应的系统设置。
- **声音与麦克风** 从顶部栏音量图标或控制中心进入。「声音输出」可调节音量或切换播放设备。「麦克风输入」可切换录音设备，实时电平条随说话声跳动。离开输入页即停止检测，不保存或上传音频。

<p align="center">
  <img src="docs/images/controls.png" width="24%" alt="控制中心的快捷操作和电脑设置入口">
  <img src="docs/images/volume.png" width="24%" alt="声音输出页可调节音量和选择播放设备">
  <img src="docs/images/microphone.png" width="24%" alt="查看默认麦克风的实时电平并切换录音设备">
  <img src="docs/images/brightness.png" width="24%" alt="分别调节三台显示器的亮度">
</p>

- **顶部菜单栏** 会为最大化和贴靠窗口预留空间。你可以调整透明度、图标样式、大小、间距和顺序，也可以自定义日期和时间格式，或让日期时间居中显示。

<p align="center">
  <img src="docs/images/icons.png" width="49%" alt="设备图标和 Dock 应用图标各有五套预设">
  <img src="docs/images/layout.png" width="49%" alt="顶部栏的图标排列、百分比和日期时间格式设置">
</p>

更多细节见 [使用说明](docs/usage.md)。

## 后台刷新与内存占用

从 v0.14.0 起，窗口切换、位置变化和简易播放器优先使用 Windows 通知。空闲时每 15 秒核对窗口，每 30 秒核对媒体状态。打开播放器详情时仍每 2 秒核对进度。系统通知不可用时会自动恢复定时检查。感谢 [ZhangStudyLife](https://github.com/ZhangStudyLife/LumaDock/tree/6b2e9566b88b4b32b104e16e6c01d6151557eb34/windows) 提供的事件通知方案。

v0.14.1 按窗口加载界面代码，后台助手通过管道通信，不再各自启动控制台进程。控制中心、日历等面板共用一个窗口，关闭后保留 20 秒供快速切换，随后释放。手动关闭顶部栏也会释放相应窗口，全屏或遮挡引起的临时隐藏仍会保留它。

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
