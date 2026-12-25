# 知时日历

一款轻量的 Windows 桌面日历小工具：接管任务栏时钟，点击右下角时间即可弹出月历、农历节气、法定节假日、黄历与实时天气。

**Windows 10 / 11 x64 · Rust · 无广告 · 无账号 · 无统计 · MIT 开源**

> 欢迎联系定制：功能、界面或同类型 Windows 桌面工具定制，联系方式见 [定制与合作](#定制与合作)。

<p align="center">
  <img src="docs/screenshots/main.png" width="360" alt="知时日历主面板">
</p>

## 功能

- **任务栏时钟接管**：点击右下角时间弹出 / 收起日历面板；右键弹出「显示日历 / 设置… / 退出」菜单。Windows 10 下接管任务栏时钟显示（两行：时间 + 星期 / 日期），深浅色任务栏自动适配；Windows 11 下保留系统原生时钟外观，仅接管点击行为。退出后任务栏时钟恢复原样。
- **月历**：公历 / 农历对照、二十四节气、法定节假日「休 / 班」角标（跨月日期同样显示）、年月快速选择。
- **黄历**：宜忌、值神、冲煞、纳音、胎神、星宿、彭祖百忌等。
- **天气**：实况 + 逐时 / 7 天预报；支持自动定位或指定城市搜索，鼠标悬停天气卡展开详情。数据来自 Open-Meteo（备用 wttr.in），无需 API Key；本地缓存上次结果，离线也能查看并标注为上次数据。
- **深色模式**：外观可选「自动 / 浅色 / 深色」，自动跟随 Windows 深浅色设置实时切换。
- **布局**：设置里可选「自动 / 竖版 / 左右」并立即生效；自动时屏幕高度不足（如 1366×768 高缩放）切换为左右布局——左列时间与黄历，右列完整月历。左右布局下设置页同样保持横向宽度并分两列显示（左「通用」、右「天气位置」），窗口高度随内容自适应，内容多时仍可用滚轮滚动；横版悬停天气卡与详情弹窗均为横向布局、在面板内显示，不改变窗口尺寸。
- **自动更新**：启动后后台检查版本、自动下载并校验；就绪后在关于页点击「立即更新」由更新助手完成替换与重启。
- **设置与自启**：开机自动启动（默认开启，可在设置中关闭）；单实例常驻托盘，静默启动不弹窗。

## 预览

| 天气悬停卡 | 天气详情 | 关于 / 项目主页 |
| :-: | :-: | :-: |
| <img src="docs/screenshots/weather-hover.png" width="250"> | <img src="docs/screenshots/weather-detail.png" width="310"> | <img src="docs/screenshots/about.png" width="250"> |

## 下载安装

前往 [Releases](https://github.com/Mad-hu/zhishi-calendar/releases) 下载最新版本，二选一：

**方式一：安装包（推荐）**

1. 下载 `ZhishiCalendar-<版本>-Setup-x64.exe` 并运行；
2. 按向导安装（默认目录 `%LOCALAPPDATA%\Programs\ZhishiCalendar`，无需管理员权限），自动创建开始菜单 / 桌面快捷方式与卸载项；
3. 程序默认静默启动（常驻系统托盘），点击任务栏右下角时间或托盘图标即可打开面板；
4. 后续版本会在后台自动检查并下载，就绪后在 **设置 → 关于 → 软件更新** 点击「立即更新」即可，安装前会先正常退出正在运行的实例。

**方式二：便携版 zip**

1. 下载 `ZhishiCalendar-<版本>-windows-x64.zip` 并解压；
2. 保持 `zhishi-calendar.exe` 与 `zhishi_clock.dll` 在同一目录，双击运行；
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

- 所有配置仅保存在本机 `%APPDATA%\ZhishiCalendar\config.json`（天气模式、城市、开机自启、外观偏好、布局偏好）。
- 缓存与下载文件位于 `%LOCALAPPDATA%\ZhishiCalendar\`：`wx\` 天气缓存、`holidays.json` 节假日缓存、`update\` 更新包与更新助手。
- 不含广告、统计 SDK、埋点或账号系统；除获取天气 / 城市搜索 / 节假日 / 检查更新外不发起任何网络请求。
- 「开机自动启动」通过当前用户注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 实现，可随时在设置中关闭。

## 从源码构建

环境要求：Rust 1.100+（MSVC 工具链，edition 2024）以及 Visual Studio Build Tools（C++ 生成工具）。项目已通过 `.cargo/config.toml` 启用静态 CRT，产物不依赖 VC++ 运行库。

```powershell
# 1. 构建任务栏时钟模块（生成 zhishi_clock.dll）
cd zhishi-clock
cargo build --release

# 2. 构建主程序（生成 zhishi-calendar.exe）
cd ..\zhishi-calendar
cargo build --release

# 3. 把两个产物放到同一目录后运行
```

产物位于 `zhishi-clock\target\release\zhishi_clock.dll` 与 `zhishi-calendar\target\release\zhishi-calendar.exe`。

### 测试与打包

```powershell
# 单元测试（版本比较、更新清单解析、天气解析、节假日数据等）
cd zhishi-calendar
cargo test --locked

# 离屏渲染冒烟测试（8 个界面状态，不启动时钟/不联网）
python tools\smoke.py

# 打包：zip + SHA256SUMS.txt + update.json + Inno Setup 安装包（需安装 Inno Setup 6.5+ / 7）
python tools\package.py
```

`tools/package.py` 的产物在 `dist\`：`ZhishiCalendar-<版本>-windows-x64.zip`、`ZhishiCalendar-<版本>-Setup-x64.exe`、`SHA256SUMS.txt`、`update.json`。
Inno Setup 路径可用环境变量 `INNO_SETUP_HOME` 指定，或安装到默认的 `Program Files\Inno Setup 7`；找不到时加 `--no-installer` 只打 zip。

### 目录结构

```
zhishi-calendar/   主程序：windows-rs 自绘界面、日历数据、天气、更新与托盘交互
zhishi-clock/      任务栏时钟注入 DLL（SetWindowsHookEx + 子类化时钟窗口）
installer/         Inno Setup 安装脚本与安装版使用说明
data/              随仓库发布的在线数据（holidays.json：法定节假日）
tools/             打包（package.py）、冒烟（smoke.py）、图标与收款码处理脚本
docs/              README 截图与赞助二维码
.github/workflows/ CI（fmt / clippy / test / 冒烟）与 Release 发布工作流
```

### 调试环境变量

| 变量 | 作用 |
| --- | --- |
| `ZHISHI_SHOW=1` | 启动后立即显示面板（默认静默） |
| `ZHISHI_MOCK=1` | 使用固定天气数据，便于离线调试 |
| `ZHISHI_DATA=<dir>` | 改用指定目录保存配置与缓存（不读写真实 `%APPDATA%`，跳过开机启动写入） |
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
