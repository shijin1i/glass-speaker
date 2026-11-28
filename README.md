# GlassSpeaker

把 Windows 电脑变成一台蓝牙音箱。手机在蓝牙里选它，声音就从电脑音箱出来。

*A tiny Windows app that turns your PC into a Bluetooth (A2DP) speaker, with a liquid-glass capsule UI.*

<img src="docs/preview.svg" width="240" align="right" alt="界面示意">

## 这是什么

Windows 10 2004 起系统自带 A2DP Sink（`Windows.Media.Audio.AudioPlaybackConnection`），但没有任何界面。这个项目就是把那套 API 包了一层：

- 上层是一根**竖条胶囊**：5 根实时电平 + 一个无文字的圆形按钮，平时贴在屏幕角落。
- 其余设置全在**托盘右键菜单**里，不占桌面空间。
- 外壳用 Tauri 2（Rust + WebView2），玻璃质感由 CSS 自绘，不用系统 Acrylic（否则圆角外会露出直角底）。

## 功能

- **一键连/断**：点按钮连接，再点断开。断开时释放 A2DP 链路，手机能立刻连回蓝牙耳机。
- **意外断开自动重连**：3 次，间隔 2.5 / 5 / 7.5 秒；自己点断开不会重连。
- **实时电平**：50ms 一次，只在已连接时跳动。
- **托盘菜单**：显示窗口 / 手机（自动列出已配对设备，可重新扫描）/ 玻璃透明度（20·40·60·80%）/ 玻璃颜色（冰白、雾蓝、薄荷、暮紫、玫瑰、石墨）/ 窗口置顶 / 开机自启 / 退出。
- **状态记忆**：窗口位置、透明度、颜色、置顶、上次用的手机，重启后都还在。
- **配色一致**：每套主题自带强调色，电平条和按钮跟着变，不会出现撞色。连接中/已连接靠"描边 vs 实心"区分，不靠换颜色。
- **关窗即驻留托盘**，托盘图标随连接状态变色。
- 不联网、无遥测、无自动更新。

## 环境要求

- Windows 10 2004 (build 19041) 或更高 —— 系统必须有 A2DP Sink 能力
- 系统自带 WebView2 Runtime（Win11 和较新的 Win10 默认都有）
- 手机已与电脑蓝牙配对

从源码构建额外需要：

- Rust 1.94+（`edition 2024`）
- Node.js 20+
- Visual Studio 2022 的 C++ 生成工具（MSVC）

## 安装

到 [Releases](../../releases) 下载 `GlassSpeaker_x.y.z_x64-setup.exe`，双击安装即可。

- 当前用户安装，不需要管理员权限
- 默认装到 `%LOCALAPPDATA%\GlassSpeaker`，安装向导里可以改目录
- 卸载在「设置 → 应用」里；卸载不会删除 `%APPDATA%\GlassSpeaker\settings.json`，重装后设置还在
- 想开机自启：托盘菜单勾「开机自启」，它注册的是安装后的 exe 路径，所以**装好之后再勾**

## 使用

1. 手机蓝牙设置里先和电脑配对（一次性）。
2. 点窗口里的圆形按钮 → 按钮先转圈呼吸，随后变实心，手机音频从电脑音箱出来。
3. 再点一下断开。
4. 右键托盘图标：换手机、调玻璃透明度/颜色、置顶、开机自启、退出。

窗口除按钮外整块都能拖动，位置会被记住。

## 从源码构建

```bash
npm install

npm run tauri dev     # 开发模式，热更新
npm run tauri build   # 打包，产物在 src-tauri/target/release/bundle/nsis/
```

> 首次 `tauri build` 会下载 NSIS 工具链，需要能访问 GitHub。国内网络可以考虑先手动把 `nsis-3.13.zip` 解压到 `%LOCALAPPDATA%\tauri\NSIS`，再放入 `Plugins\x86-unicode\additional\nsis_tauri_utils.dll`，bundler 会按哈希校验后直接复用。

## 已知限制

这几条是实测结论，不是没做完：

1. **手机音量和 Windows 音量是两段独立增益。** 手机调的是蓝牙送来的信号幅度，不会同步到系统音量滑块——Windows 的接收端没有暴露 AVRCP 绝对音量接口。手机拉满时信号接近满刻度，此时系统音量若被顶高会非常响。
2. **没有曲目信息、播放/暂停、切歌。** Windows 不为 A2DP 接收流创建媒体会话，SMTC 查不到任何东西。
3. **电平是电脑默认输出端点的整体峰值**，其它程序的声音也会让它跳；而且它读的是音量旋钮之前的信号，看表不小不代表听着不小。

## 目录结构

```
src/                       前端（Svelte 5 + TS）
  App.svelte               胶囊界面：电平 + 电源按钮
  styles/glass.css         玻璃变量与 6 套配色
src-tauri/src/
  main.rs                  命令、窗口事件、自启插件
  a2dp.rs                  A2DP 连接/重连/设备枚举/电平采样
  tray.rs                  托盘图标与右键菜单
  settings.rs              设置读写（%APPDATA%\GlassSpeaker\settings.json）
src-tauri/icons/           程序与安装包图标（source.svg 是矢量源）
docs/preview.svg           界面示意
release/                   已构建的安装包
```

## 隐私

- 程序不发起任何网络请求，没有统计、崩溃上报、自动更新。
- 日志只写在程序目录下的 `logs\`，按天滚动保留 7 份，内容只有启动、设备扫描数量、连接状态这类事件。
- 设置文件只有透明度、颜色、置顶、上次的设备 ID、窗口坐标。

## 许可证

MIT，见 [LICENSE](LICENSE)。第三方依赖遵循各自许可证。

---

<sub>Built with Tauri 2 · Svelte 5 · WinRT `AudioPlaybackConnection` · Core Audio</sub>
