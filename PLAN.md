# GlassSpeaker 项目规划（v0.2）

> 工作名 GlassSpeaker，可改。本文是后续开发的执行依据，变更需先改本文再动代码。
> v0.2 起方向从 AirPlay 改为 A2DP（蓝牙接收），AirPlay 的实现留在本地 `archive/airplay/`，不随仓库发布。

## 1. 目标

把 Windows 电脑变成一个蓝牙音箱：手机在系统里选择本机播放，声音就从电脑音箱出来；配一个自绘液态玻璃的迷你竖条界面，平时只占一角。

### 1.1 必须做到
- 手机上选一次就连上，不自动抢占（耳机优先，需要外放时才切过来）。
- 窗口极简：一根电平动画 + 一个无文字的连接/断开按钮，除按钮外整窗可拖动。
- 断开后释放蓝牙链路，手机能立刻连回耳机。
- 其余设置全在托盘右键菜单：显示窗口、手机选择、玻璃透明度、玻璃颜色、窗口置顶、开机自启、退出。
- 设置持久化，重启后恢复（透明度、颜色、置顶、上次的手机、窗口位置）。
- 关窗驻留托盘，可开机静默自启（带开关）。
- 安全：不联网、无遥测、日志只在本机。

### 1.2 明确不做
- AirPlay（已实测放弃，见第 2 节），代码在 `archive/airplay/`。
- 曲目信息、播放控制、进度条（Windows 不为 A2DP 接收流创建媒体会话，SMTC 拿不到，见 8.2）。
- 视频镜像、多人共享、Android 专属功能。

## 2. 为什么不做 AirPlay（2026-11-27 实测结论）

| 项 | 结果 |
|---|---|
| 音量（DACP 逐格） | 可用 |
| 播放/暂停、切歌 | 可用 |
| 拖动进度、随机播放 | iPhone 拒绝，无法实现 |
| 视频类 App（哔哩哔哩等） | 音频全零、无声，原因未确认 |
| 断开后手机状态 | 手机仍显示“正在连接”，不会自动切回扬声器 |

视频 App 无声是硬伤，因此回到 A2DP。`archive/airplay/` 里的引擎、vendor/shairplay、旧前端与旧 Cargo.toml 只作本地存档，不参与编译，也不随仓库发布。

## 3. 技术路线

- **接收**：WinRT `Windows.Media.Audio.AudioPlaybackConnection`（Windows 10 2004+ 自带 A2DP Sink）。
  - `GetDeviceSelector()` + `DeviceInformation::FindAllAsyncAqsFilter()` 枚举已配对音源。
  - `TryCreateFromId()` → `Start()` → `Open()`，同步调用即可，不需要异步运行时。
  - `Close()` 释放链路；`StateChanged` 监听意外断开。
- **电平**：Core Audio `IAudioMeterInformation::GetPeakValue()`，读默认渲染端点，每 50ms 一次。
- **外壳**：Tauri 2 + Svelte 5 + TypeScript + Vite。
- **依赖**：`tauri`（`tray-icon`）、`windows 0.62.2`（与 Tauri 依赖树同版本）、`tauri-plugin-autostart`、serde、tracing 系列。

## 4. 架构

```
手机 ──A2DP 蓝牙──▶ AudioPlaybackConnection ──▶ 默认渲染端点（电脑音箱）
                          │ 状态/重连
                          ▼
                     a2dp.rs（A2dp）
        ├─ toggle()：连接 / 断开
        ├─ use_device(id)：换手机，正连着就断开重连
        ├─ 意外断开自动重连 3 次（2.5 / 5 / 7.5 秒）
        ├─ meter_loop：50ms 推 level 事件（仅已连接时）
        └─ 事件：link（idle/connecting/connected）、level、fail
                          │
      ┌───────────────────┼────────────────────┐
      ▼                   ▼                    ▼
  main.rs             tray.rs              App.svelte
  命令：toggle       托盘图标 + 右键菜单     竖条胶囊界面
        link         设备列表 / 透明度 /      电平条 + 圆形按钮
        settings     颜色 / 置顶 / 自启 / 退出
                          │
                     settings.rs
                %APPDATA%\GlassSpeaker\settings.json
```

- 前端只发命令、只收事件；状态单向流动。
- 关窗 = 隐藏窗口，进程留在托盘；只有托盘「退出」会结束进程。
- 日志：程序目录下 `logs\`，按天滚动，保留 7 份。

## 5. 界面（液态玻璃竖条）

- 窗口 88×244，无边框、透明、不显示在任务栏；四周留 12px 透明边画阴影，圆角外全透明（不用系统 Acrylic，否则圆角外会露出直角底）。
- 内容：上方 5 根电平条（已连接时才动，读的是电脑整体输出），下方一个 44px 圆形电源按钮。
- 按钮三态：灰（未连接）/ 主题色描边呼吸（连接中）/ 主题色实心＋光晕（已连接）；连接失败时左右抖一下。
- 拖动：`mousedown` 调 `startDragging`，跳过按钮。
- 玻璃由 CSS 变量驱动：
  - `--alpha` 由透明度档位换算（20% 档 = 不透明度 0.8）。
  - `data-color` 切换 6 套预设，每套定义底色、两处高光、**强调色渐变**（电平条和按钮共用，保证同色系）。
  - 预设：冰白（唯一浅色，文字自动压深）、雾蓝、薄荷、暮紫、玫瑰、石墨。

## 6. 托盘

- 图标：代码生成的 32×32 圆角玻璃块 + 电源符号（4×4 超采样），不引入图片资源；连着时整块变主题蓝紫，断开为深灰。
- 左键点图标显示/隐藏窗口，右键出菜单。
- 菜单：显示窗口 / 手机（动态列表 + 重新扫描）/ 玻璃透明度（20·40·60·80%）/ 玻璃颜色（6 套）/ 窗口置顶 / 开机自启 / 退出。
- 开机自启用 `tauri-plugin-autostart`，登录时带 `--hidden` 启动，只在托盘待着；勾选状态以系统注册表为准，不另存。

## 7. 设置

`%APPDATA%\GlassSpeaker\settings.json`，先写 `.json.tmp` 再改名：

```json
{ "transparency": 20, "color": "graphite", "on_top": false, "device": "<设备 ID 或 null>", "pos": [x, y] }
```

- `pos` 是窗口左上角物理像素坐标，`null` 表示用配置里的居中位置。
- 拖动窗口时高频触发 `Moved` 事件：先只记在内存，距上次写盘满 700ms 才落盘一次；托盘「退出」前再强制补写一次，避免拖完立刻退出丢位置。
- 启动时若该坐标已不在任何显示器上（换了屏、拔了副屏），忽略它回到居中，避免窗口跑到屏幕外找不回来。

## 8. 已知限制

### 8.1 手机音量与电脑音量互不同步
实测（2026-11-28，30 秒采样）：手机在最低→最高之间滑动时，电脑端点音量始终不变，但信号峰值在 0.010 → 0.985 之间变化。即手机是在**削蓝牙送来的信号幅度**，不是去改 Windows 的音量。Windows 的接收端没有提供 AVRCP 绝对音量接口，代码层面拿不到手机音量值。

结论：手机管“送多大声”，电脑管“放多大声”，两段独立增益，都有效。已决定不做额外音量 UI。注意手机拉满时峰值接近满刻度，电脑音量被顶高会非常响。

### 8.2 没有曲目信息和播放控制
Windows 不为 A2DP 接收流创建媒体会话，SMTC 查不到，故界面不显示曲名、不提供播放控制。

### 8.3 端点音量低不代表出问题
电平表读的是音量旋钮之前的峰值，所以看表不小不代表听着不小。实际听感由「手机的流幅度 × 系统音量」决定，两边都很低时才会觉得声音小。

## 9. 打包与分发

### 9.1 打包
- 产物：`release/GlassSpeaker_0.1.0_x64-setup.exe`（NSIS，约 2.1 MB，x64）。
- 当前用户安装、免管理员，默认装到 `%LOCALAPPDATA%\GlassSpeaker`（约 12 MB），同时建开始菜单快捷方式并登记卸载项；安装向导有目录页，可改到其它盘。
- 运行依赖系统自带的 WebView2。
- 开机自启注册的是**安装后的** exe 路径，因此必须装好之后再勾选；换目录重装后需重新勾选。
- 重新打包：`npm run tauri build`。
  - NSIS 工具链缓存在 `%LOCALAPPDATA%\tauri\NSIS`，首次打包会自动下载（需能访问 GitHub）。若卡在 `Downloading ... nsis-3.13.zip`，可手动下载该 zip 与 `nsis_tauri_utils.dll` 放进此目录，bundler 校验哈希通过后直接复用，不再联网。

### 9.2 分发注意
- 日志只写程序目录下的 `logs\`，内容仅启动、设备扫描数量、连接状态；不含用户名、设备 MAC、绝对路径。发布前抽查一遍即可。
- 程序不主动访问互联网，无遥测、无自动更新。
- 仓库不包含 AirPlay 试验代码（`archive/`），因此不涉及 LGPL。

## 10. 目录

```
GlassSpeaker/
├─ README.md / LICENSE / PLAN.md
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ tauri.conf.json          窗口 88×244、透明、无边框、不进任务栏、默认不显示
│  ├─ capabilities/default.json
│  ├─ icons/                   程序与安装包图标（source.svg 为矢量源）
│  └─ src/
│     ├─ main.rs               命令 toggle/link/settings，自启插件，关窗即隐藏
│     ├─ a2dp.rs               连接、重连、设备枚举、电平
│     ├─ tray.rs               托盘图标与菜单
│     └─ settings.rs           设置读写
├─ src/
│  ├─ App.svelte               竖条界面
│  ├─ styles/glass.css         玻璃变量与 6 套配色
│  └─ main.ts / index.html
├─ docs/preview.svg            界面示意
├─ release/                    NSIS 安装包产物
└─ archive/                    本地存档，不随仓库发布（已 gitignore）
   ├─ airplay/                 AirPlay 时代的引擎、vendor/shairplay、旧前端
   └─ tools/probe.rs           音频端点诊断工具（需重新加回 src/bin 才能编译）
```

## 11. 进度

| 阶段 | 内容 | 状态 |
|---|---|---|
| A1 | 归档 AirPlay，新 A2DP 引擎，竖条窗口 | 完成（2026-11-28 实测：连接/断开/重连/电平/拖动正常） |
| A2 | 托盘菜单、设置持久化、颜色与透明度 | 完成（菜单、6 套配色、置顶、关窗驻留均正常） |
| A3 | 托盘图标统一风格、音量问题定位、开机自启 | 完成（图标改为自绘；音量结论见 8.1；自启可开关） |
| A4 | 记住窗口位置、打包（NSIS 安装包） | 完成（安装包见第 9 节） |

每个阶段结束时停下演示，确认后再进入下一阶段。

## 12. 已确认约定

1. 技术栈：Tauri 2 + Svelte 5 + TypeScript。
2. 软件名暂用 GlassSpeaker。
3. 音量控制不做额外交互：手机管幅度、电脑管总音量。
4. 开机自启要做，且必须能在托盘菜单里关掉。
5. 界面只保留电平 + 一个按钮，其余设置一律进托盘菜单，不扩张主窗口。
