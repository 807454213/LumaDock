# Luma Dock

给 Windows 用的桌面 Dock 栏 + 透明顶部菜单栏，支持免安装直接运行。

## 怎么下载和使用

**[点这里下载最新版（v0.9.0 · Windows 64 位）](https://github.com/807454213/LumaDock/releases/download/v0.9.0/LumaDock-0.9.0-win-x64.zip)** · [查看全部版本](https://github.com/807454213/LumaDock/releases)

1. 把压缩包**整个解压**出来（不要在压缩包里直接点开）。
2. 双击 `LumaDock.exe` 就能运行，不需要额外装其他环境。
3. 点 Dock 最右边的齿轮可以改外观和设置；想退出时，右键桌面右下角托盘图标选「退出」就行。

> 仅支持 Windows 10 / 11（64 位）。程序没买代码签名，第一次打开如果弹出 Windows 提示，点「更多信息 → 仍要运行」即可。

## 主要功能

- **底部 / 侧边 Dock**：固定常用软件、拖动排序、悬停放大和预览窗口、自动隐藏、开机自启。
- **顶部菜单栏**：自定义透明度、图标样式/大小/间距/顺序，以及日期时间格式；最大化窗口会自动避让不挡标题栏。
- **快捷控制**：点顶部栏图标可直接切换播放设备、调节内外屏亮度、连 Wi-Fi/蓝牙、切换电源模式；鼠标在亮度/音量图标上滚轮也能直接调，右键直达对应系统设置。

更多细节见 [使用说明](docs/usage.md)。

## 开发者自己编译

需要 Windows 10/11 x64、Node.js 24、.NET Framework 4.8：

~~~powershell
git clone https://github.com/807454213/LumaDock.git
cd LumaDock
npm ci
npm run native
npm run build
npm start
~~~

常用命令：`npm test`（测试）、`npm run pack`（本地打包）、`npm run pack:public`（生成不含个人配置的公开 ZIP）。

## 隐私与开源协议

- 你的配置保存在 `%APPDATA%\Luma Dock\dock.json`，不上传任何数据。
- 自有代码采用 [MIT 协议](LICENSE) 开源；界面玻璃组件来自 [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass)，图标来源见 [licenses/](licenses/)。
