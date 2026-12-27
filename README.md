# Luma Dock

Windows 10 / 11 x64 的桌面 Dock 和透明顶部栏。把常用应用、窗口预览、音乐、日历、设备和临时文件放在桌面上下两端。

**[下载 v0.20.1 安装版 EXE](https://github.com/807454213/LumaDock/releases/download/v0.20.1/LumaDock-0.20.1-Setup-x64.exe)** · [下载免安装版 ZIP](https://github.com/807454213/LumaDock/releases/download/v0.20.1/LumaDock-0.20.1-win-x64.zip) · [使用说明](docs/usage.md) · [历次发行](https://github.com/807454213/LumaDock/releases)

首次使用推荐 EXE，双击后点「安装」即可。两个版本都支持软件内更新。下载包未进行代码签名，可核对 [EXE 校验值](https://github.com/807454213/LumaDock/releases/download/v0.20.1/LumaDock-0.20.1-Setup-x64.exe.sha256) 或 [ZIP 校验值](https://github.com/807454213/LumaDock/releases/download/v0.20.1/LumaDock-0.20.1-win-x64.zip.sha256)。

## v0.20.1 分体玻璃与自动隐藏

![夜航玻璃顶部栏，左侧常用入口、中间灵动岛、右侧设备状态](docs/images/duo-moon-bar.png)

<p align="center">
  <img src="docs/images/duo-sea-center.png" width="32%" alt="潮汐玻璃，浅蓝亮面控制中心">
  <img src="docs/images/duo-matte-center.png" width="32%" alt="夜航，深色哑光控制中心">
  <img src="docs/images/duo-moon-center.png" width="32%" alt="夜航玻璃，深蓝半透明控制中心与青柠绿强调色">
</p>

在 **偏好设置 → 外观与通用** 选择「潮汐玻璃」「夜航」或「夜航玻璃」。顶部栏分成三段，Dock 将应用和系统工具分开。控制中心也可以切换到[竖向滑杆](docs/images/duo-vertical.png)。以上为原生窗口截图，使用示例曲目。

- **计时与提醒**　在控制中心启动倒计时，悬停灵动岛即可暂停或继续。在日历选中日期，点击铃铛添加定时提醒。
- **Dock 文件夹**　把桌面快捷方式拖入 Dock 即可固定。拖到另一个固定应用的中心稍停，即可归到一起。
- **自动隐藏**　全屏或最大化时，顶部栏自动收起。鼠标在顶边或 Dock 所在边缘短暂停留约 0.1 秒即可唤醒。快速掠过不会触发，打开面板时对应的栏会保持显示。

### 版本选择

日常使用推荐 **[v0.20.1](https://github.com/807454213/LumaDock/releases/tag/v0.20.1)**。旧版供回退和对照，其他版本的源码保留在 [Tags](https://github.com/807454213/LumaDock/tags)。

| 版本 | 代表性变化 |
| --- | --- |
| [v0.19.7](https://github.com/807454213/LumaDock/releases/tag/v0.19.7) | 晨光与夜色，保留整条顶部栏和一体式 Dock |
| [v0.18.0](https://github.com/807454213/LumaDock/releases/tag/v0.18.0) | 首个 Rust 原生正式版，免安装包缩小至约 1.9 MiB |
| [v0.17.5](https://github.com/807454213/LumaDock/releases/tag/v0.17.5) | 最后一个 Electron 正式版，保留经典玻璃界面 |
| [v0.8.0](https://github.com/807454213/LumaDock/releases/tag/v0.8.0) | 最早公开版，提供应用启动、窗口预览和设备控制 |

## v0.19.7 晨光与夜色

![晨光顶部栏，悬停在灵动岛上显示播放控制](docs/images/studio-bar.png)

<p align="center">
  <img src="docs/images/studio-controls.png" width="32%" alt="晨光控制中心，包含播放卡片和亮度、音量滑杆">
  <img src="docs/images/studio-moon.png" width="31.5%" alt="夜色日历中的节假日、调休标记和天气">
  <img src="docs/images/studio-night.png" width="32%" alt="夜色控制中心，已启用的设备以蓝色突出显示">
</p>

在 **偏好设置 → 外观与通用** 选择「晨光」或「夜色」。顶部栏出现月亮或太阳按钮时，点一下就能切换。升级会保留现有设置与自定义图标。要复现上图，可将顶部栏不透明度设为 **25%**、Dock 设为 **35%**，灵动岛选择「黑曜石」。[查看外观设置截图](docs/images/studio-settings.png)

- **音乐联动**　开启灵动岛音乐后，悬停即可切歌，曲名与时间保持原位。控制中心也能暂停、切歌，点曲名可进入[播放详情](docs/images/studio-music.png)。
- **声音与麦克风**　蓝色勾选标出默认设备，输入页保留实时电平条。再点一次当前麦克风即可切换静音。
- **顶部栏自动隐藏**　当前屏幕的前台应用全屏或最大化时，顶部栏自动隐藏。鼠标移到屏幕顶边即可唤醒，移开后自动收起。可在「顶部栏」中开启「始终显示顶部栏」。

截图来自 v0.19.7 原生窗口，曲目和天气为示例数据。程序沿用 Rust 原生绘制，无需安装 Electron 或 WebView2。

## v0.19.6 声音输出标识与顶部栏点击修复

声音面板用蓝色勾选标出「默认输出」，用绿色声波和「正在播放」标出检测到音频信号的设备。即使应用单独指定了其他输出，也能看出声音从哪里播放。

点击顶部栏按钮打开面板，再点同一个按钮即可收起。点其他按钮直接切换面板，点顶部栏空白处关闭。即使已经从控制中心进入设备详情，再点控制中心也能收起整个面板。

## v0.19.5 界面焕新与全天预报

设置页把相关开关放在一起，控制中心用蓝色图标标出已开启的设备。面板减少了背景文字干扰，顶部栏和 Dock 的不透明度仍可单独调节。

<p align="center">
  <img src="docs/images/studio-calendar.png" width="32%" alt="晨光日历、调休标记与天气卡片">
  <img src="docs/images/studio-forecast.png" width="32%" alt="逐时天气与未来七天的温度范围">
  <img src="docs/images/studio-hourly.png" width="32%" alt="全天气温曲线和分时段的降水概率、湿度与风速">
</p>

在日历中点 **「七天」→「全天」**，或直接点七日预报中的某一天。点击气温曲线可查看对应整点的预报，滚动鼠标滚轮可切换时段。图中为示例数据，时间以所选城市为准。

## 内存占用实测

在 Windows 10 x64 上，Luma Dock 空闲时的**专用工作集为 12.99 MiB，专用提交为 27.24 MiB**。本机使用 v0.19.4 新界面体验版，顶部栏不透明度为 28%，Dock 全透明且自动隐藏。运行约 20 分钟后，在面板关闭时连续采样 30 秒。

下表为 **v0.19.5 验证版**在独立桌面上的实测结果。顶部栏和常显 Dock 的不透明度分别为 28% 和 48%。

| 场景 | 专用工作集 | 专用提交 |
| --- | ---: | ---: |
| 启动后空闲 | 11.02 MiB | 17.32 MiB |
| 打开日历 | 14.65 MiB | 21.92 MiB |
| 关闭日历 30 秒后 | 12.82 MiB | 20.01 MiB |

每 0.5 秒汇总主程序及所有子进程的内存，取各场景的中位数。采样期间未观察到独立的原生助手进程。专用工作集表示当前驻留在物理内存中的私有页面，专用提交包含可能已换出的私有内存，两项不能相加。实际占用会随图标数量、屏幕缩放和使用情况变化。[查看测试脚本](scripts/measure-desktop.ps1)

## v0.19.4 天气详情页

点击顶部栏时间或 Dock 日历，选择城市后点 **「七天」**，就能看到当前气温、体感温度、逐时天气和七日预报。点右上角的返回箭头，月历会保留你刚才选中的日期。

<p align="center">
  <img src="docs/images/weather-sun.png" width="32%" alt="晴天的天气详情页，暖色山景和逐时天气">
  <img src="docs/images/weather-rain.png" width="32%" alt="小雨的天气详情页，雨丝、带伞提示和七日温度条">
  <img src="docs/images/weather-night.png" width="32%" alt="夜间的天气详情页，月亮、星空和跨午夜的逐时预报">
</p>

三张原生面板截图使用示例数据，依次为晴天、小雨和夜间。实际预报由 Open-Meteo 提供，时间以所选城市为准。山景随天气和昼夜切换，静置时无需持续重绘。

## v0.19.3 节假日历与紧凑面板

- 点击顶部栏时间即可查看常见节日。月历用红色「休」标记放假、蓝色「班」标记补班。选中日期可以同时看到节日和当日安排。
- 内置 2004 至 2027 年中国大陆放假调休安排，离线可查。后续年份随软件更新补充。
- 蓝牙和 Wi-Fi 的开关移到标题旁，扫描入口移到右上角。声音和电池模式改为分段切换，控制中心、快捷电源和设置页也换上了更紧凑的按钮。

<p>
  <img src="docs/images/holiday-calendar.png" alt="春节假期和补班标记" width="310">
  <img src="docs/images/compact-controls.png" alt="新版控制中心" width="330">
</p>

## v0.19.2 修复 Dock 自动隐藏闪烁

开启自动隐藏后，鼠标离开图标、停在 Dock 上方或两端的空白处时，Dock 会正常收起，不再反复弹出。快速划过屏幕边缘仍可唤醒，原有悬停放大、窗口预览和收起延时保持不变。

## v0.19.1 稳定性修复

- 重复点击已选中的显示器、主题或快捷键时，不再误报「操作未完成」。
- 快速切换日期时，晚到的天气数据不会覆盖当前选择。查询失败时可直接重试当天或七天预报。
- 系统下载目录暂时不可用时，灵动岛会自动重试监听。恢复后无需重启 Luma Dock。

## v0.19.0 灵动岛联动与天气预报

- **滚轮切换活动**　鼠标停在灵动岛上，滚动查看音乐、定时关机、更新与下载进度、蓝牙设备、暂存架、电源和日期。约 8 秒后回到默认活动。
- **长按控制音乐**　有曲目时，长按主胶囊即可展开大封面、播放控制和进度条。点时间仍可打开日历。
- **设备与下载提醒**　连接耳机、插拔电源或拖入暂存文件时，灵动岛会短暂显示状态。支持识别系统下载目录中正在增长的 `.crdownload` 和 `.part` 文件，点击可打开下载目录。
- **蓝牙设备图标**　自动识别耳机、音箱、鼠标、键盘等设备，也可手动指定图标。设备和驱动支持时会显示电量。
- **七天天气**　查询并选择城市，点「七天」即可查看每天的最低温、最高温、天气图标与中文描述。点「收起」返回月历。

在「偏好设置 → 灵动岛」中开启时间居中、动态状态和音乐活动，即可使用灵动岛的音乐控制。

## v0.18.1 的变化

![流光渐变图标与悬停放大效果](docs/images/hybrid-dock.png)

- 「流光渐变」去掉应用图标外面的渐变底色，保留原图轮廓和透明区域，在边缘加上细高光。
- 鼠标悬停时，光晕跟随图标的颜色和形状。快速移开时，光晕从当前亮度淡出。图标加载时就会准备好光效，放大时直接复用。
- 在「偏好设置 → 图标与排列 → Dock 图标」中选择「流光渐变」。已经选用这套图标的用户升级后直接生效。

## v0.18.0 的变化

- Rust 主程序使用 GDI+ 分层窗口，Direct2D 软件绘制光影与玻璃，DirectWrite 负责文字。无需常驻 Electron 或 WebView2。玻璃使用高光和透明合成，不采集桌面画面。
- 顶部栏复用已绘制的空白底板。应用图标在缩放前准备好透明像素，文字缓存只保留字形占用的范围。最后一个面板关闭 8 秒后释放底板和绘制临时位图。
- 设备服务默认在进程内运行。兼容助手和升级程序随包提供，按需使用。
- 播放器只提供相对进度时，音乐详情显示整数百分比。能取得时长时显示分秒。拖动定位的精度保持不变。

<p align="center">
  <img src="docs/images/hybrid-track.png" width="44%" alt="有时长的歌曲显示分秒">
  <img src="docs/images/hybrid-percent.png" width="44%" alt="只提供相对进度的歌曲显示整数百分比">
</p>

截图来自原生窗口的隔离测试，使用示例曲目和应用。要使用图中风格，可在「偏好设置」选择墨黑主题、顶部栏 28%、Dock 48% 和「流光渐变」图标。已有自定义图标优先显示。

## 使用和升级

1. **安装版**双击 EXE，按需勾选桌面快捷方式，点「安装」。默认安装到当前用户的 `%LOCALAPPDATA%\Programs\Luma Dock`，可从开始菜单启动，从 Windows「设置 → 应用」卸载。**免安装版**请将 ZIP 完整解压到可写目录，保留 `resources` 和 `locales`，双击 `LumaDock.exe`。
2. 旧版用户可在软件内检查更新。跨版本升级建议先保存原目录及 `%APPDATA%\Luma Dock\dock.json`。手动升级时先从系统托盘退出旧版，解压到新目录，按需复制 `resources\app\personal-icons`。
3. 在「偏好设置 → 更新」查看当前版本。要回退，退出此版后运行保留目录中的程序。上一个 Electron 正式版见 [v0.17.5](https://github.com/807454213/LumaDock/releases/tag/v0.17.5)。

## 常用操作

- **底部 Dock** 支持自动隐藏、侧边停靠、拖动排序和悬停预览。把桌面快捷方式拖入 Dock 即可固定。拖到另一个固定图标中心稍停即可创建文件夹，也可按住 Ctrl 直接分组。回收站支持查看占用与清空确认。
- **顶部栏** 可以拖动排列图标。点击时间打开日历和天气，点击曲名进入播放详情，悬停可直接控制播放。
- **文件** 拖动文件夹到常用文件夹图标上稍停可预览列表，放开即可收藏。拖到暂存架或灵动岛可暂存路径，之后多选拖出。
- **控制中心** 快速调节亮度和音量、切换网络或音频设备、管理热点及电源模式。麦克风电平仅在打开输入页时读取。

## 从源码编译

在 Windows 10/11 x64 上准备 Node.js 24、.NET Framework 4.8、Rust x64 工具链。使用 MSVC 工具链时安装 Visual Studio 的「使用 C++ 的桌面开发」和 Windows SDK。使用 GNU 工具链时需要 MinGW-w64 链接器和 windres。原生工程位于 [desktop-gdi](desktop-gdi/README.md)。打开项目根目录，在 PowerShell 中执行以下命令。

~~~powershell
npm.cmd ci
npm.cmd run native
npm.cmd test
npm.cmd run test:rust
npm.cmd run smoke
npm.cmd run pack:public
npm.cmd run pack:setup
npm.cmd run test:setup
~~~

`npm.cmd start` 启动 Rust 开发版，会使用现有的 Luma Dock 配置。`npm.cmd run desktop` 只生成便携目录。`npm.cmd run pack:public` 在 `release/rust-版本号/` 生成不含个人文件的 ZIP 和 SHA-256 文件，已有同名目录时另建目录。`npm.cmd run pack` 可能带上本地自定义图标及 `personal.json`，请勿分发。`npm.cmd run start:legacy` 和 `npm.cmd run pack:legacy` 保留旧版入口。

生成 EXE 时使用 Inno Setup 7.1.1，确保 `ISCC.exe` 在 PATH 中，或将环境变量 `ISCC` 指向编译器。安装包从公开 ZIP 生成，先核对 SHA-256、版本及文件清单。若 ZIP 在另建目录中，使用 `npm.cmd run pack:setup -- "目录路径"` 指定该目录。用 PowerShell 7 在未安装此安装版的测试账户执行 `npm.cmd run test:setup`，也可用同样的方式传入目录。测试会安装、修复并卸载临时副本。

## 隐私与开源协议

配置保存在本机的 `%APPDATA%\Luma Dock\dock.json`。已有配置首次通过 Rust 版写入时，程序会在旁边保留 `dock.pre-rust.json`，已有备份不会被覆盖。

自有代码采用 [MIT 协议](LICENSE)，允许使用、修改和分发。旧版网页玻璃组件来自 [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass)，图标来源和各自的许可证见 [licenses/](licenses/)。
