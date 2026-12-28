**简体中文** · [English](README.en.md)

# 知时日历

点击任务栏时钟即弹出的轻量桌面日历：**农历节气 · 法定节假日 · 黄历 · 实时天气 · 待办与到点提醒 · 整点报时**，还能把数据交给你的 AI 工具读写。

**Windows 10 / 11 x64 · Rust 原生轻量（单目录几 MB） · 无广告 · 无账号 · 无统计 · MIT 开源**

[![Release](https://img.shields.io/github/v/release/Mad-hu/zhishi-calendar?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-blue)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Language](https://img.shields.io/badge/language-Rust-orange)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

> 欢迎联系定制：功能、界面或同类型 Windows 桌面工具定制，联系方式见 [定制与合作](#定制与合作)。

<p align="center">
  <img src="docs/screenshots/main.png" width="310" alt="知时日历浅色主面板">
  &nbsp;&nbsp;
  <img src="docs/screenshots/main-dark.png" width="310" alt="知时日历深色主面板">
</p>
<p align="center"><sub>浅色 / 深色主题实时跟随系统，支持竖版与左右横版两种布局</sub></p>

## 功能

- **任务栏时钟接管**：点击右下角时间弹出 / 收起日历面板；右键弹出「显示日历 / 设置… / 退出」菜单。Windows 10 下接管任务栏时钟显示（两行：时间 + 星期 / 日期），深浅色任务栏自动适配；Windows 11 下保留系统原生时钟外观，仅接管点击行为。退出后任务栏时钟恢复原样。
- **月历**：公历 / 农历对照、二十四节气、法定节假日「休 / 班」角标（跨月日期同样显示）、年月快速选择。
- **黄历**：宜忌、值神、冲煞、纳音、胎神、星宿、彭祖百忌等。
- **天气**：实况 + 逐时 / 7 天预报；支持自动定位或指定城市搜索，鼠标悬停天气卡展开详情。数据来自 Open-Meteo（备用 wttr.in），无需 API Key；本地缓存上次结果，离线也能查看并标注为上次数据。
- **双布局 + 深浅色**：竖版与「左右横版」（左列时间与黄历、右列月历）可一键切换；屏幕高度不足时自动切横版，横版设置页双列自适应。外观自动跟随 Windows 深浅色。
- **「记事」插件（v1.1.8 新增，按需加载）**：待办 / 提醒 / 纪念日 / 备忘四类事项，支持农历日期与每天 / 每 N 天 / 每周 / 每月 / 每年 / 每小时周期重复、待办按次勾选完成；日历格子右上角显示未完成数徽标，悬停日期浮出当天事项清单，双击日期或点击徽标直达记事窗口。
- **到点提醒与整点报时**：独立直角置顶提醒弹窗（稍后 10 分钟 / 完成 / 知道了）、响铃并发送 Windows 系统通知；整点报时可设时段与分钟，内置清脆钟声 / 叮咚 / 木质轻敲三种音色，支持 mp3/wav/m4a 本地自定义音频与试听/停止，全天事项默认提醒时刻可配。
- **丝滑中文输入与多行编辑**：解决输入法组字消息密集导致的卡顿（按键响应 <1ms）；支持空格、退格/Delete、`Ctrl+A/C/X/V`、选区高亮与拖拽；备注框加高支持多行自动折行与回车换行，粘贴保留换行。
- **开放数据 + 原生 AI skills（v1.1.8 新增）**：配置 `config.json` 与记事 `notes.json` 都是程序目录旁 `data\` 下的普通 UTF-8 JSON（不可写时回退 `%APPDATA%\ZhishiCalendar`）。后台不做自动文件轮询：用附带 `zhishi_notes.py` 写数据后脚本会自动发送系统广播消息 `ZhishiCalendarReload`「敲门」通知日历毫秒级重读配置与待办（多实例同时运行也都能收到；也可手动跑 `zhishi-calendar.exe --reload` 或 `zhishi_notes.py notify` 发信号）；不发信号时可在「设置 → 功能」分别点「重载配置」（只重读 `config.json`）/「重载待办数据」（只重读 `notes.json`）按钮，或重启日历生效（配置支持只写部分字段深合并）；改坏 JSON 保留内存数据并在覆盖前自动备份 `*.external.bak`。随包附赠 `skills/zhishi-calendar/SKILL.md`（完整字段/枚举/周期说明）与 `scripts/zhishi_notes.py` 脚本，可直接交给 Claude Code / Cursor / WorkBuddy 等 AI 工具读写记事和自定义配置。
- **自动更新**：启动后后台检查版本、自动下载并校验；就绪后在关于页点击「立即更新」由更新助手完成替换与重启。
- **设置与自启**：开机自动启动（默认开启，可在设置中关闭）；系统托盘图标可在「设置 → 通用」开关（隐藏后仍可通过任务栏时钟左键/右键操作）；单实例常驻，静默启动不弹窗。

## 界面预览

**「记事」与提醒（v1.1.8）**

| 记事列表：四类专属图标 · 逾期/周期标签 · 完成按钮 | 新建记事：多行备注自动折行与回车换行 |
| :-: | :-: |
| <img src="docs/screenshots/events-list.png" width="340" alt="记事列表"> | <img src="docs/screenshots/events-edit.png" width="340" alt="新建记事多行备注"> |

**日历与记事联动 · 到点提醒弹窗**

| 日历悬停当天事项清单 | 直角到点提醒弹窗 |
| :-: | :-: |
| <img src="docs/screenshots/evtip.png" width="290" alt="日历悬停记事气泡"> | <img src="docs/screenshots/reminder-popup.png" width="340" alt="到点提醒弹窗"> |

**设置与天气详情**

| 设置 → 功能：插件开关 · 报时音色 · 打开数据/技能 | 左右横版布局 | 天气详情 |
| :-: | :-: | :-: |
| <img src="docs/screenshots/settings-features.png" width="250" alt="功能设置页"> | <img src="docs/screenshots/landscape.png" width="360" alt="左右横版布局"> | <img src="docs/screenshots/weather-detail.png" width="260" alt="天气详情"> |

## 下载安装

前往 [Releases](https://github.com/Mad-hu/zhishi-calendar/releases) 下载最新版本，二选一：

**方式一：安装包（推荐）**

1. 下载 `ZhishiCalendar-<版本>-Setup-x64.exe` 并运行；
2. 按向导安装（默认目录 `%LOCALAPPDATA%\Programs\ZhishiCalendar`，无需管理员权限），自动创建开始菜单 / 桌面快捷方式与卸载项；
3. 程序默认静默启动（常驻系统托盘），点击任务栏右下角时间或托盘图标即可打开面板；
4. 后续版本会在后台自动检查并下载，就绪后在 **设置 → 关于 → 软件更新** 点击「立即更新」即可，安装前会先正常退出正在运行的实例。

**方式二：便携版 zip**

1. 下载 `ZhishiCalendar-<版本>-windows-x64.zip` 并解压；
2. 保持解压后的完整目录结构（`zhishi-calendar.exe`、`zhishi_clock.dll`、`plugins\` 记事插件、`skills\` AI 技能文档）原样在一起，双击运行即可；
3. 便携版同样支持自动更新（替换当前目录下的文件，请确保目录有写入权限）。

其他说明：

- 首次运行默认开启「开机自动启动」，可在 **设置 → 常规设置** 中关闭；
- 退出：右键任务栏时间或托盘图标 → **退出**（会恢复任务栏时钟并卸载钩子）；
- 目前仅在 Windows 10 与 Windows 11 23H2 上实测通过；其他版本如遇问题欢迎提 Issue；
- 程序暂未进行代码签名，从 GitHub 下载的 exe 首次运行可能触发 SmartScreen 提示，选择「更多信息 → 仍要运行」即可；
- 每个发布包的校验值见 Release 附件中的 `SHA256SUMS.txt`。

## 使用说明

| 操作 | 说明 |
| --- | --- |
| 左键任务栏时间 / 托盘图标 | 弹出或收起日历面板 |
| 右键任务栏时间 / 托盘图标 | 显示日历 / 设置… / 退出 |
| 点击面板外部 | 自动收起面板 |
| 鼠标悬停天气区域 | 展开天气卡片；点击「查看详情」打开天气弹窗 |
| 设置 → 功能 → 记事开关 | 启用 / 关闭「记事」插件（关闭即卸载 DLL，不占内存） |
| 双击日期 / 点击格子右上角数字徽标 / 标题栏 ✎ | 打开记事窗口（双击具体日期可直接新建该日事项） |
| 记事窗输入框快捷键 | `Enter` 保存（备注框内为换行）；`Esc` 取消/返回；`Ctrl+A/C/X/V` 全选复制剪切粘贴；`Shift+方向键` 扩选；鼠标拖拽选区 |
| 设置 → 常规设置 → 外观 | 自动（跟随系统）/ 浅色 / 深色 |
| 设置 → 常规设置 → 布局 | 自动 / 竖版 / 左右（立即生效并记住偏好） |
| 设置 → 天气位置旁「?」 | 鼠标悬停查看天气来源与定位说明 |
| 设置 → 关于 → 软件更新 | 查看更新状态；新版本就绪后点击「立即更新」 |
| `←` / `→` | 切换月份 |
| `↑` / `↓` | 按周切换选中日期 |
| `T` | 回到今天 |
| `Esc` | 关闭弹窗 / 设置 / 选择器 |

## 数据来源与隐私

| 数据 | 来源 | 说明 |
| --- | --- | --- |
| 天气实况与预报 | [Open-Meteo](https://open-meteo.com/)（主源） / [wttr.in](https://wttr.in/)（备用） | 仅发送城市经纬度，无账号、无 API Key；结果缓存到本地 |
| 城市搜索 | Open-Meteo Geocoding API | 仅发送输入的关键字 |
| 自动定位 | [ipwho.is](https://ipwho.is/)（备用 [myip.ipip.net](https://myip.ipip.net/)） | 通过 IP 归属地估算城市，不读取系统定位权限，不保存位置 |
| 农历 / 节气 / 黄历 | [tyme4rs](https://crates.io/crates/tyme4rs) 1.5 | 本地计算；已与 lunar-javascript 1.7.9 在 2025–2027 年逐日逐字段比对一致 |
| 法定节假日 | 国务院办公厅 2026 / 2027 年放假安排 | 内置数据兜底；启动时如本地无缓存或未覆盖下一年，从本仓库 `data/holidays.json` 拉取一次并保存到本地，有数据不再重复请求 |
| 软件更新 | GitHub Releases（`Mad-hu/zhishi-calendar`） | 启动后检查一次；下载后做 SHA-256 校验 |

- 配置与记事仅保存在本机数据目录：默认是程序目录旁的 `data\`（安装版 `%LOCALAPPDATA%\Programs\ZhishiCalendar\data\`），不可写时回退 `%APPDATA%\ZhishiCalendar\`；`config.json` 存设置（天气模式、城市、开机自启、托盘显隐、外观、布局、整点报时、插件开关），`notes.json` 存记事数据。全新解压的便携包使用独立干净的 `data\`，不会拉入其它旧版的 `%APPDATA%` 数据；老便携版升级（同级有旧 `plugins\zhishi-events\data.json`）与老安装版覆盖安装（同级有卸载器）会自动把旧数据复制进 `data\` 且不覆盖已有新文件。
- 程序目录下的 `skills\zhishi-calendar\` 是给其他 AI 工具使用的技能说明（`SKILL.md`）与读写脚本（`scripts\zhishi_notes.py`），可复制到 AI 工具的技能目录或直接让它读取。
- 缓存与下载文件位于 `%LOCALAPPDATA%\ZhishiCalendar\`：`wx\` 天气缓存、`holidays.json` 节假日缓存、`update\` 更新包与更新助手。
- 不含广告、统计 SDK、埋点或账号系统；除获取天气 / 城市搜索 / 节假日 / 检查更新外不发起任何网络请求。
- 「开机自动启动」通过当前用户注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 实现，可随时在设置中关闭。

## 从源码构建

环境要求：Rust 1.100+（MSVC 工具链，edition 2024）以及 Visual Studio Build Tools（C++ 生成工具）。项目已通过 `.cargo/config.toml` 启用静态 CRT，产物不依赖 VC++ 运行库。

```powershell
# 1. 构建任务栏时钟模块（生成 zhishi_clock.dll）
cd zhishi-clock
cargo build --release

# 2. 构建「记事」插件（生成 zhishi_events.dll，发布包内名为 zhishi-events.dll）
cd ..\zhishi-events
cargo build --release

# 3. 构建主程序（生成 zhishi-calendar.exe）
cd ..\zhishi-calendar
cargo build --release

# 4. 运行目录组织：
#    zhishi-calendar.exe + zhishi_clock.dll 同级；zhishi_events.dll 放 plugins\zhishi-events.dll；
#    需要记事功能时把 skills\ 也复制到 exe 同级（或设置 ZHISHI_EVENTS_DLL 指定插件路径）
```

产物位于 `zhishi-clock\target\release\zhishi_clock.dll`、`zhishi-events\target\release\zhishi_events.dll` 与 `zhishi-calendar\target\release\zhishi-calendar.exe`。也可以直接用打包脚本一键构建并组装（见下）。

### 测试与打包

```powershell
# 主程序与记事插件单元测试
cd zhishi-calendar; cargo test --locked; cd ..
cd zhishi-events; cargo test --locked; cd ..

# 离屏渲染冒烟测试（54 个界面状态，不启动时钟钩子/不联网；需先完成 release 构建）
python tools\smoke.py

# 真实进程 E2E 测试（拉起便携沙盒日历，覆盖托盘显隐、双重重载分离、AI 脚本+信号重载、
# 记事窗口键盘/中文输入保存、报时试听关闭停声、横版双列点击、重启恢复与单实例唤醒）
python tools\e2e_test.py --report dist/e2e-report.json

# 发布门禁：Review + E2E 通过后生成签核文件，未通过 verify 的版本无法被 CI 发布
python tools\release_gate.py verify --tag v1.1.9

# 重新生成 README 展示截图（需要 pip install pillow）
python tools\capture_screenshots.py

# 打包：zip + SHA256SUMS.txt + update.json + Inno Setup 安装包（需安装 Inno Setup 6.5+ / 7）
python tools\package.py
```

`tools/package.py` 的产物在 `dist\`：`ZhishiCalendar-<版本>-windows-x64.zip`、`ZhishiCalendar-<版本>-Setup-x64.exe`、`SHA256SUMS.txt`、`update.json`。
Inno Setup 路径可用环境变量 `INNO_SETUP_HOME` 指定，或安装到默认的 `Program Files\Inno Setup 7`；找不到时加 `--no-installer` 只打 zip。
推送 `v*` 标签到 GitHub 会触发 `release.yml`，且受**发布门禁**保护：必须存在 `docs/release-gates/<tag>.json`（记录通过的 Code Review 结论、E2E 报告哈希与当前代码指纹 `code_digest`），且 tag 版本号与 `Cargo.toml`、`CHANGELOG.md` 一致；流水线先验证签核，再强制重跑单元测试、54 状态冒烟和完整 E2E，打包后再次带 CI 的 E2E 报告校验门禁，全部通过才调用 GitHub Release 发布（正文由 `tools/release_notes.py` 生成）。签核后若改动任何代码，门禁会要求重新 Review + E2E + 签核，杜绝未验证代码上线。

### 目录结构

```
zhishi-calendar/   主程序：windows-rs 自绘界面、日历数据、天气、更新与托盘交互
zhishi-clock/      任务栏时钟注入 DLL（SetWindowsHookEx + 子类化时钟窗口）
zhishi-events/     「记事」插件 DLL（待办 / 提醒 / 纪念日 / 备忘、农历与周期重复）
skills/            给其他 AI 工具使用的数据读写技能（SKILL.md + scripts/zhishi_notes.py）
installer/         Inno Setup 安装脚本与安装版使用说明
data/              随仓库发布的在线数据（holidays.json：法定节假日）
tools/             打包（package.py）、冒烟（smoke.py）、E2E（e2e_test.py）、发布门禁（release_gate.py）与说明/截图脚本
docs/              README 截图、发布门禁签核记录（release-gates/）与赞助二维码
.github/workflows/ CI（三 crate 构建、单测、冒烟、E2E）与带发布门禁的 Release 自动发布工作流
```

### 调试环境变量

| 变量 | 作用 |
| --- | --- |
| `ZHISHI_SHOW=1` | 启动后立即显示面板（默认静默） |
| `ZHISHI_MOCK=1` | 使用固定天气数据，便于离线调试 |
| `ZHISHI_DATA=<dir>` | 改用指定数据 / 缓存目录（不读写真实数据目录，跳过开机启动写入） |
| `ZHISHI_OPEN_EVENTS=1` | 启动后立即打开记事窗口（测试 / 调试） |
| `ZHISHI_NOW="2026-12-25 09:30:00"` | 固定当前时间（用于离屏截图） |
| `ZHISHI_STATE=ok\|hover\|wxw\|settings\|about\|...` | 配合 `ZHISHI_CAPTURE` 指定离屏渲染状态 |
| `ZHISHI_THEME=light\|dark` | 截图使用的主题（默认浅色） |
| `ZHISHI_LAYOUT=landscape\|portrait` | 截图使用左右 / 竖版布局 |
| `ZHISHI_UPDATE=checking\|uptodate\|downloading\|ready\|failed` | 截图时指定关于页更新状态 |
| `ZHISHI_CAPTURE=out.bmp` | 离屏渲染单帧到 BMP 后退出（不启动时钟线程） |
| `ZHISHI_SCALE=2` | 截图缩放倍率（1–4） |
| `ZHISHI_NO_UPDATE=1` | 启动时不检查更新（测试用） |
| `ZHISHI_NO_HOLIDAY=1` | 启动时不拉取在线节假日（测试用） |
| `ZHISHI_CLOCK_DLL=path.dll` | 指定时钟 DLL 路径 |
| `ZHISHI_EVENTS=1` | 离屏截图时加载记事插件并填充徽标（配合 `ZHISHI_DATA`） |
| `ZHISHI_EVENTS_DLL=path.dll` | 指定记事插件 DLL 路径（开发/测试用） |

## 定制与合作

**欢迎联系定制**：需要为本工具增加功能、调整界面，或定制类似的 Windows 桌面小工具（任务栏常驻、桌面面板、企业内部效率工具等），都可以直接联系：

- 邮件：[450287549@qq.com](mailto:450287549@qq.com)（请注明来意与大致需求）
- Issue：[提交 Issue](https://github.com/Mad-hu/zhishi-calendar/issues)（适合通用需求与 bug 反馈）

可承接方向举例：企业私有天气源 / 节假日表、界面与品牌配色、托盘与任务栏行为定制、开机自启与静默运行策略、内部系统集成等。

## 赞助支持

如果觉得好用，欢迎扫码请作者喝杯咖啡。**纯自愿，不影响任何功能，也不提供任何额外权益**；收款码只展示在本仓库，应用内「关于 → 项目主页」按钮只负责跳转到本仓库。

| 微信 | 支付宝 |
| :-: | :-: |
| <img src="docs/sponsor_wechat.png" width="220" alt="微信收款码"> | <img src="docs/sponsor_alipay.png" width="220" alt="支付宝收款码"> |
| 微信收款码 | 支付宝收款码 |

> 收款码仅用于个人自愿赞赏；请以本仓库页面展示的二维码为准。

## 已知限制

- 仅支持 Windows 10 / 11 x64；在 Windows 11 上仅接管点击行为，不改变时钟外观；Windows XP / 7 / 8 等旧系统不支持。
- 法定节假日表需随国务院办公厅通知更新：程序会优先使用本地缓存 / 在线 `data/holidays.json`，离线且未覆盖的年份按周末规则显示。
- 自动定位基于 IP 归属地，可能与实际位置存在偏差，可在设置中手动指定城市。
- 天气数据来自第三方免费接口，网络异常时会回退到上次缓存并标注为过期数据；从未成功获取过时显示加载失败并支持手动重试。
- 自动更新需要能访问 GitHub Releases；更新包未做代码签名，替换后的程序仍可能触发 SmartScreen 提示。
- 屏幕高度不足时默认自动使用左右布局，也可在设置中固定为竖版或左右；左右布局下设置页保持横向宽度并分两列（左「通用」、右「天气位置」），内容超出时可用滚轮滚动；横版天气悬停卡与详情弹窗在面板内横向展示，不撑高窗口。

## 开源协议

[MIT](LICENSE) © 2026 Mad-hu

界面与图标为本项目原创；第三方依赖的许可证清单见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。
