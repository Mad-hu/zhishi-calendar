**简体中文** · [English](README.en.md)

# 知时日历

点击任务栏时钟即弹出的轻量桌面日历：**农历节气 · 法定节假日 · 黄历 · 实时天气 · 待办与到点提醒 · 整点报时 · 外观自定义**，还能**用一句话让 AI 直接帮你加待办、换配色、改设置**。数据完全开放给本机文件与 AI 工具。品牌 Logo「知中藏时」：朱砂方底记事纸卡，「口」中藏「时」。

**Windows 10 / 11 x64 · Rust 原生轻量（几 MB） · 无广告 · 无账号 · 无统计 · MIT 开源**

[![Release](https://img.shields.io/github/v/release/Mad-hu/zhishi-calendar?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-blue)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Language](https://img.shields.io/badge/language-Rust-orange)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

## 用一句话，让 AI 管你的日历

不用翻菜单、不用记快捷键——把 `skills/zhishi-calendar/` 交给 Claude Code / Cursor / WorkBuddy 等 AI 工具，直接说人话就行：

> **你**：帮我加个每周一 14:30 的项目周会提醒，弹窗加响铃，另外把预设颜色换成朱砂红、整点报时开 8 点到 22 点。
>
> **AI**：好的，我已更新你的知时日历——
>
> | 事项 | 内容 |
> | --- | --- |
> | 新增提醒 | 项目周会 · 公历 2026-12-28 起 · 每周一 14:30 · 弹窗 + 响铃 |
> | 预设颜色 | 朱砂红（`accent_preset: "vermilion"`） |
> | 整点报时 | 开启 08:00–22:00，音色「木质轻敲」 |
>
> 已写入 `notes.json` / `config.json` 并通知正在运行的日历立即重载，现在就能在桌面上看到。

更多自然语言示例：

| 你说 | AI 做什么 |
| --- | --- |
| “帮我加个腊月初二的农历生日提醒，每年重复” | 农历纪念日 `cal:"lunar"` + `repeat: yearly`，每年自动提醒 |
| “我明天有什么待办？” | 读取 `notes.json`，列出到期事项与完成状态 |
| “把今天这个待办标成完成” | 写入 `done` 完成记录，日历徽标数字实时减一 |
| “把日历换成深色 + 墨蓝预设色，天气城市改成成都” | 改 `config.json` 并广播重载，立即生效 |
| “把整点报时改成 9 点到 18 点，用自定义音频” | 更新 `chime` 时段、音色与本地音频路径 |

**为什么能这么用**：知时日历把设置与记事都存成本地 JSON，程序**不做任何后台轮询**；AI 改完后发一条本地窗口消息（`ZhishiCalendarReload`），运行中的日历毫秒级重载，不重启、不联网、数据不出本机。详细字段与脚本用法见下方「AI 读写数据」。

## 功能预览

### 1. 月历 · 农历节气 · 黄历 · 真透明圆角

公历农历对照、二十四节气、法定节假日「休 / 班」角标、黄历宜忌与冲煞本地计算；浅色 / 深色自动跟随系统，点击任务栏时钟即弹即隐（右键任务栏时钟进菜单）。窗口采用 DirectComposition 逐像素透明圆角，Windows 10 / 11 圆角一致顺滑，四周 1px 细描边在浅色壁纸上边界也清晰。

| 浅色主题（竖版） | 深色主题（竖版） |
| :-: | :-: |
| <img src="docs/screenshots/main.png" width="265" alt="浅色主面板"> | <img src="docs/screenshots/main-dark.png" width="265" alt="深色主面板"> |

### 2. 外观：模式 · 预设颜色 · 文字 · 背景图 · 材质 · 透明度

「设置 → 外观」把全部个性化集中在一页（标题栏齿轮左侧常驻**调色盘快捷图标**，一键直达），从上到下 5 个分块：

- **外观模式**：四段切换 `自动`（跟随系统深浅）/ `浅色` / `深色` / `自定义`，同一张卡里排着 **9 个预设颜色色点**（经典 / 朱砂红 / 青瓷 / 墨蓝 / 暮紫 / 琥珀 / 樱粉 / 碧涛 / 檀木），点一下即整体换配色，选中色点带高亮环与 ✓，右上角显示当前名称。标准模式（自动 / 浅色 / 深色）下只跟随预设颜色；一旦改动文字色、字号或透明度，就自动切到「自定义」并沿用一个明暗基准（浅色 / 深色 / 跟随系统），已改动项数显示在模式说明里；切回标准模式时自定义内容保留但不生效。
- **文字**：**6 类文字角色**（一级标题 / 二级标题 / 正文 / 强调文字 / 特殊标记 / 弱化文字）各配一个色块（显示当前色值与透明度），点开弹出**颜色选择器**——明度-饱和度方块、色相条、透明度条与 `#RRGGBB` / 透明度数值输入，支持「跟随主题」（清除该角色覆盖）与「完成」；下方是**文字大小**滑块（90%～115%）。
- **自定义背景图**：最多保存 6 张本地图片（标题显示 `N/6`），点选缩略图即切换背景、右上角 × 删除、末尾「＋ 添加图片」；主面板、记事窗口同步换肤，自动叠加浅/深可读性底衬，**背景图浓度滑块（0%～100%）** 拖动实时预览、松手保存；开启自定义背景图后，面板上的次级文字与非本月日期会自动提高对比度，在明亮图片区域也清晰可读。
- **材质**：**液态玻璃特效**开关（默认关闭），不依赖自定义背景也能单独开启——全部界面切换为磨砂玻璃 + 镜面高光（主面板整窗水面光泽与各卡片、设置页各卡片与弹层、记事窗口与提醒弹窗、天气悬停卡与详情弹窗），鼠标移过卡片时高光跟随指针；搭配自定义图片时，浓度滑块可让画面在全磨砂毛玻璃（0%）与原图清晰玻璃（100%）之间平滑过渡。
- **透明度**：**页面背景透明度**（主界面与设置页底板透出桌面）与**卡片透明度**（每一张卡片 / 模块的底色）两条滑块（0%～100%），拖动实时预览、松手自动保存，可与玻璃、背景图叠加。

配置也可交给 AI 脚本修改：`accent_preset` / `style_colors` / `custom_base` / `style_text_size` / `style_bg_alpha` / `style_card_alpha` / `skin` / `skin_images` / `skin_level_pct` / `glass`（旧版把预设名写进 `skin` 的配置会自动迁移到 `accent_preset`）。

<p align="center"><img src="docs/screenshots/settings-appearance.png" width="265" alt="外观设置页"> &nbsp; <img src="docs/screenshots/color-picker.png" width="265" alt="文字颜色选择器"></p>

**用好了效果非常惊艳**——下面是用一张极光山湖图（仓库里附带 `docs/backgrounds/aurora-demo.jpg`）作为自定义背景、暗色外观、浓度 80% 并打开「材质 → 液态玻璃」的实拍效果：整块面板化作磨砂「水面」，极光、雪山与倒影从卡片下透出来，日历和卡片像水滴浮在上面。

<p align="center">
  <img src="docs/screenshots/main-glass.jpg" width="265" alt="液态玻璃 + 自定义背景：竖版主面板">
  &nbsp;&nbsp;
  <img src="docs/screenshots/appearance-glass.jpg" width="265" alt="液态玻璃 + 自定义背景：外观设置页">
</p>
<p align="center"><img src="docs/screenshots/landscape-glass.jpg" width="620" alt="液态玻璃 + 自定义背景：横版左右布局"></p>

### 3. 左右横版布局

屏幕高度不足时自动切换（也可在设置中固定竖版或横版）：左列时间、天气与黄历，右列完整月历；横版设置页同步双列排布。

<p align="center"><img src="docs/screenshots/landscape.png" width="620" alt="左右横版布局"></p>

### 4. 天气实况与预报详情

自动定位或搜索城市，悬停天气区展开实况详情卡（体感、湿度、风力、紫外线、三天趋势），点击详情查看逐时与 7 天预报；断网时展示本地缓存并标注。

| 天气悬停详情卡 | 天气详情弹窗 |
| :-: | :-: |
| <img src="docs/screenshots/weather-hover.png" width="245" alt="天气悬停卡"> | <img src="docs/screenshots/weather-detail.png" width="390" alt="天气详情弹窗"> |

### 5. 「记事」插件：待办 / 提醒 / 纪念日 / 备忘

四类专属图标与状态标签、农历日期与周期重复；标题支持中英文流畅输入、`Ctrl+A/C/X/V` 与选区编辑，备注框加高多行自动折行，按 `Enter` 保存、备注框内回车换行。记事窗口同样支持透明圆角与自定义背景图。

| 记事列表（图标分类 / 标签 / 完成按钮） | 新建记事（多行备注自动折行） |
| :-: | :-: |
| <img src="docs/screenshots/events-list.png" width="295" alt="记事列表"> | <img src="docs/screenshots/events-edit.png" width="295" alt="新建记事"> |

### 6. 日历联动与到点提醒

日历格子右上角徽标显示未完成数，悬停日期浮出当天事项清单，双击日期或点徽标直达记事窗口；到点弹出独立圆角置顶提醒（稍后 10 分钟 / 完成 / 知道了），响铃并发送系统通知，支持整点报时与自定义提示音。

| 悬停日期看当天事项 | 到点提醒弹窗 |
| :-: | :-: |
| <img src="docs/screenshots/evtip.png" width="235" alt="日历悬停当天事项"> | <img src="docs/screenshots/reminder-popup.png" width="265" alt="到点提醒弹窗"> |

### 7. 功能设置 · 数据重载 · 自动更新

记事插件按需加载（关闭即卸载 DLL）；报时时段、内置音色与本地自定义音频试听都在一张卡里；「重载配置」与「重载待办数据」分开互不干扰，一键打开数据目录与 AI 技能说明；关于页展示与主图标一致的「知中藏时」矢量标识，后台自动下载校验新版本，点击「立即更新」完成替换重启。

| 设置 → 功能（插件 / 报时 / 重载与数据） | 设置 → 关于（自动更新） |
| :-: | :-: |
| <img src="docs/screenshots/settings-features.png" width="235" alt="功能设置页"> | <img src="docs/screenshots/about.png" width="235" alt="关于与自动更新"> |

## AI 读写数据（开放 JSON + Skills）

- **普通 JSON 文件**：数据在程序目录旁 `data\` 下——`config.json` 存设置、`notes.json` 存记事（UTF-8、支持只写部分字段深合并，`style_colors` 为整表覆盖便于删键；目录不可写时回退 `%APPDATA%\ZhishiCalendar`，全新便携包不会串入旧系统数据）。
- **生效方式（0 后台轮询）**：用附带脚本读写后会自动发送系统广播 `ZhishiCalendarReload` 通知日历立即重载；手动改文件后可点界面上的「重载配置 / 重载待办数据」、运行 `zhishi-calendar.exe --reload` / `zhishi_notes.py notify`，或重启日历生效。配置写坏不崩溃、不覆盖，自动备份 `*.external.bak`。
- **交给你的 AI 工具**：把 `skills\zhishi-calendar\` 目录交给 Claude Code / Cursor / WorkBuddy 等即可（上面「用一句话，让 AI 管你的日历」就是它）。里面是自包含的 `SKILL.md` 字段说明与 `scripts\zhishi_notes.py`（纯标准库、零联网）。脚本子命令：`list` / `add` / `update` / `done` / `delete` / `config` / `path` / `validate` / `notify`（参数用 `--help` 查看；`--no-notify` 放在子命令前可只写盘不发通知）。自然语言示例：`帮我加个每周一 14:30 的周会提醒` / `腊月初二生日每年提醒` / `把预设颜色换成朱砂红` / `开液态玻璃并用这张图当背景` / `把强调文字改成橙色、卡片半透明`——AI 会自己选子命令并广播重载。
- **也能这样改设置**：`python zhishi_notes.py config set accent_preset=vermilion theme=dark chime.on=true chime.from=8 chime.to=22 chime.sound=wood`（点号写法改报时等嵌套字段；支持的键：`mode` `city` `auto_start` `tray_icon` `theme` `custom_base` `layout` `events_enabled` `default_time` `accent_preset` `skin` `skin_file` `skin_images` `skin_level` `skin_level_pct` `glass` `style_colors` `style_text_size` `style_bg_alpha` `style_card_alpha` `chime.*`；自定义文字色示例：`style_colors={"accent":"#ff8800"}`；单独改文字色 / 字号 / 透明度会自动切到自定义外观模式，不用额外写 `theme=custom`）。
- **Skill 市场**：本 Skill 也已免费上架 [Agensi（AI Agent Skill 市场）](https://www.agensi.io/skills/zhishi-calendar-chinese-calendar-reminders)，可直接在 Claude / Cursor 等接入的 AI 里搜索到；仓库内 `skills\` 版本始终保留，内容一致。

## 下载安装

前往 [Releases](https://github.com/Mad-hu/zhishi-calendar/releases) 下载最新版，二选一：

- **安装包（推荐）**：运行 `ZhishiCalendar-<版本>-Setup-x64.exe`（默认装到 `%LOCALAPPDATA%\Programs\ZhishiCalendar`，无需管理员权限）。
- **便携版 zip**：解压 `ZhishiCalendar-<版本>-windows-x64.zip` 后直接运行，保持 `zhishi-calendar.exe`、`zhishi_clock.dll`、`plugins\`、`skills\` 原样放在一起。

几点说明：

- 默认静默驻留、开启「开机自动启动」（**设置 → 常规设置** 可关，托盘图标也可在此隐藏，隐藏后点任务栏时钟照样打开）。退出请右键任务栏时钟或托盘图标 → **退出**。
- 程序未做代码签名：首次运行如遇 SmartScreen，选「更多信息 → 仍要运行」即可；SHA-256 校验值见 Release 附件 `SHA256SUMS.txt`。
- 支持 Windows 10 / 11 x64（实测 Win10 与 Win11 23H2）：Win10 会接管成双行时钟外观，Win11 保留原时钟样式仅接管点击；自动定位按 IP 估算城市（可手动指定），IP 偏差或节假日未覆盖年份请知悉。

## 常用操作

| 操作 | 说明 |
| --- | --- |
| 左键 / 右键任务栏时钟（或托盘图标） | 左键弹出或收起面板；右键「显示日历 / 设置… / 退出」 |
| 双击日期 / 点格子徽标 / 点标题栏 ✎ | 打开记事窗口（双击具体日期直接新建该日事项） |
| 点标题栏调色盘图标 | 直接进入「设置 → 外观」换配色、改文字色 / 背景图 / 透明度 |
| 记事窗快捷键 | `Enter` 保存（备注框内为换行）、`Esc` 取消/返回、`Ctrl+A/C/X/V` 剪贴板、`Shift+方向键` 或拖拽扩选 |
| 日历键盘快捷键 | `←` / `→` 切月，`↑` / `↓` 按周选日期，`T` 回到今天，`Esc` 关闭弹窗/设置或收起面板 |
| 面板外点击 | 自动收起主面板 |

## 隐私与数据来源

- **网络只用于必要数据**：天气 [Open-Meteo](https://open-meteo.com/)（备用 [wttr.in](https://wttr.in/)，仅传经纬度、免 API Key）与城市搜索；IP 归属地估算定位 [ipwho.is](https://ipwho.is/)；节假日缺缓存或未覆盖下一年时从本仓库 `data/holidays.json` 拉取一次并缓存；更新检查与下载走 GitHub Releases（SHA-256 校验）。
- **本地计算与本地存储**：农历 / 节气 / 黄历用 [tyme4rs](https://crates.io/crates/tyme4rs) 1.5 本地计算（已与 lunar-javascript 1.7.9 在 2025–2027 年逐日比对一致）；自启通过 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 实现；缓存位于 `%LOCALAPPDATA%\ZhishiCalendar\`；除上述用途外不发起任何网络请求，无广告、无统计 SDK、无账号。

## 从源码构建

环境：Rust 1.100+（MSVC 工具链，edition 2024）与 Visual Studio Build Tools（已配置静态 CRT，产物不依赖 VC++ 运行库）。

```powershell
# 构建三个产物（也可直接运行 python tools/package.py 一键构建并打包）
cd zhishi-clock;    cargo build --release; cd ..
cd zhishi-events;   cargo build --release; cd ..
cd zhishi-calendar; cargo build --release; cd ..

# 手动运行目录：zhishi-calendar.exe 与 zhishi_clock.dll 同级；
# 记事插件放 plugins\zhishi-events.dll，skills\ 放 exe 同级

# 测试与门禁
cd zhishi-calendar; cargo test --locked; cd ..
cd zhishi-events;   cargo test --locked; cd ..
python tools\smoke.py                                  # 105 个界面状态离屏渲染冒烟
python tools\e2e_test.py --report dist/e2e-report.json # 真实进程鼠标键盘 E2E（19 个场景）
python tools\release_gate.py verify --tag v1.2.0      # 校验 Code Review + E2E 发布门禁签核

# 打包与 README 截图（打包 Inno Setup 需 6.5+，可用 INNO_SETUP_HOME 指定路径）
python tools\package.py            # 输出到 dist\：安装包、zip、SHA256SUMS.txt、update.json
python tools\capture_screenshots.py # 需 pip install pillow
```

**发布门禁**：推送 `v*` 标签会触发 `release.yml`，必须存在与当前代码指纹 `code_digest` 完全一致的 `docs/release-gates/<tag>.json`（记录通过的 Code Review 与 E2E 报告哈希），且 CI 重跑单测、冒烟和真实进程 E2E、最终发布前二次校验门禁通过后才上线；签核后改动任何源码都会让门禁失效。

**目录结构**：

```text
zhishi-calendar/  主程序（自绘界面、日历、天气、托盘、更新）   zhishi-clock/  任务栏时钟注入 DLL
zhishi-events/    记事插件 DLL（待办/提醒/纪念日/备忘）        skills/        AI 读写技能与脚本
tools/            打包、离屏冒烟、E2E、门禁与截图脚本         installer/     Inno Setup 安装脚本
data/             在线节假日数据 holidays.json                docs/          README 截图、门禁签核与赞助码
```

常用调试环境变量：`ZHISHI_SHOW=1`（启动即显示）、`ZHISHI_MOCK=1`（固定天气离线调试）、`ZHISHI_DATA=<dir>`（隔离数据目录）、`ZHISHI_OPEN_EVENTS=1`（启动即开记事窗）；离屏截图 `ZHISHI_CAPTURE` 系列参数见 `tools/smoke.py` 与 `tools/capture_screenshots.py`。

## 定制、赞助与开源

- **定制与合作**：功能增减、界面品牌配色或同类 Windows 桌面效率工具定制，欢迎邮件 [450287549@qq.com](mailto:450287549@qq.com) 或提交 [Issue](https://github.com/Mad-hu/zhishi-calendar/issues)。
- **赞助支持**：若觉得好用欢迎自愿请作者喝杯咖啡（不影响任何功能、不提供额外权益）：

<p align="center">
  <img src="docs/sponsor_wechat.png" width="150" alt="微信收款码"> &nbsp;&nbsp;&nbsp;
  <img src="docs/sponsor_alipay.png" width="150" alt="支付宝收款码"><br>
  <sub>微信 · 支付宝（仅用于个人自愿赞赏）</sub>
</p>

[MIT](LICENSE) © 2026 Mad-hu · 界面与图标原创；第三方依赖许可证见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。
