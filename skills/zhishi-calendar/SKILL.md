---
name: zhishi-calendar
description: 读取和修改「知时日历」（ZhishiCalendar，Windows 任务栏日历）的记事数据 notes.json 与设置 config.json。当用户提到知时日历、日历记事、待办/提醒/纪念日/备忘、农历生日、周期重复事项、整点报时、日历外观与个性化（外观模式/预设配色/文字颜色与字号/页面与卡片透明度/液态玻璃/自定义背景图）、布局/天气城市设置，或要求“帮我在日历里加个提醒/看看我有哪些待办”时使用。
---

# 知时日历 · 数据读写技能

知时日历把**所有用户数据都存成普通 JSON 文件**，放在一个“数据目录”里。本技能告诉你文件在哪、字段怎么写、改完如何让程序立刻生效。你可以直接编辑 JSON，也可以调用附带脚本 `scripts/zhishi_notes.py`（Python 3 标准库即可）。

## 1. 找到数据目录

数据目录按以下顺序确定（与程序 `store::dir()` 一致）：

1. 环境变量 `ZHISHI_DATA`（测试 / 隔离实例）；
2. **程序目录旁的 `data\`**：安装版默认在 `%LOCALAPPDATA%\Programs\ZhishiCalendar\data`，便携版在解压目录的 `data\`；程序首次运行会从旧位置把配置和记事复制过来；
3. 程序目录不可写时（例如装进 `C:\Program Files`）回退到 `%APPDATA%\ZhishiCalendar`。

数据目录内：

| 文件 | 内容 |
| --- | --- |
| `notes.json` | 记事数据：待办、提醒、纪念日、备忘（含周期重复、农历、完成记录） |
| `config.json` | 程序设置：外观、布局、天气位置、开机自启、记事插件开关、整点报时与全天提醒时刻 |
| `config.json.external.bak` / `config.json.invalid.bak` | 外部或启动时写坏的配置备份（程序自动生成） |
| `notes.json.external.bak` / `notes.json.corrupt.bak` | 写坏或损坏的记事备份（程序自动生成） |

快速定位：

```bash
python scripts/zhishi_notes.py path
# 或显式指定目录（便携版解压在别处时）
python scripts/zhishi_notes.py --data-dir "D:\ZhishiCalendar\data" path
```

在设置 → 功能页底部也有「打开数据目录」按钮，页面会直接显示当前路径。

## 2. 修改后如何生效

程序运行中即可直接改文件。**首选方式是用附带脚本写，写完自动“敲门”通知日历立即重载**（外部触发，后台 0 轮询）：

程序**不做后台自动文件轮询**，外部修改只有三种生效途径：
1. **发信号立即重载（首选，用 `zhishi_notes.py` 写会自动发）**：`add` / `update` / `delete` / `done` / `config set` 在原子写盘并校验成功后，会自动发送注册窗口消息广播 `ZhishiCalendarReload`；所有正在运行的日历实例收到后立即重读 `config.json` 与 `notes.json` 并刷新徽标/列表/设置，毫秒级生效（后台 0 常驻监听线程、0 轮询）。若不想自动通知，可在子命令前加全局参数 `--no-notify`。
2. **手动发信号（直接手改 JSON 后）**：保存后任选一种方式主动“敲门”，日历立即重读两个文件：
   - `python scripts/zhishi_notes.py notify`（输出“已通知…”说明日历正在运行并已收到信号）；
   - 运行 `<程序目录>/zhishi-calendar.exe --reload`（发完通知立即退出）；
   - 也可用 `zhishi-calendar.exe --reload` 发完广播即退出（不会新开第二个日历窗口，原实例继续运行）。
3. **不发信号时**：只会在**下次启动日历**，或用户在「设置 → 功能」手动点击「重载配置」（只重读 `config.json`）/「重载待办数据」（只重读 `notes.json`）按钮后生效。
- 建议**先写临时文件再整体替换**（脚本已内置原子写），不要原地截断重写，避免程序读到半截文件。
- 外部改成非法 JSON 时：程序保留内存里原有数据，不会崩溃；下次程序自己保存前会把坏文件备份成 `*.external.bak` 再覆盖。
- `config.json` 支持“只写要改的键”合并（未写的键保持当前值）；但**程序自己保存设置时会用内存中的完整配置重写整个文件**：手动改了 `config.json` 后务必先发信号、点重载或重启让它生效，再让用户在界面里改其它开关，否则未加载的手改内容会被界面保存覆盖。
- 文件必须是 **UTF-8 JSON**（允许带 BOM），**不支持注释**（JSON 标准不支持，写 `//` 会导致解析失败）。字段说明写在本文件里即可。

## 3. `notes.json` 结构

```json
{
  "v": 1,
  "chime": { "on": false, "from": 7, "to": 23, "minute": 0, "sound": "chime" },
  "defaultTime": "09:00",
  "events": [
    {
      "id": "e1766800000000",
      "type": "todo",
      "title": "交房租",
      "cal": "solar",
      "date": "2026-12-25",
      "time": "09:00",
      "remind": "both",
      "repeat": { "kind": "monthly", "day": 25 },
      "note": "每月自动转给房东",
      "done": {}
    }
  ]
}
```

顶层字段：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `v` | number | 数据版本，**必须为 `1`**，否则整个文件会被视为无效并备份 |
| `events` | array | 记事列表（见下表）；可以为空数组 |
| `defaultTime` | string | 全天事项默认提醒时刻 `HH:MM`。程序实际以 `config.json` 的 `default_time` 为准，两处建议保持一致 |
| `chime` | object | 插件内部旧的整点报时配置；**程序启动后会接管报时并关闭它**，保持默认即可，不要靠它开关报时 |

`events[]` 字段（除 `id` / `type` / `title` / `date` 外都可省略，省略用默认值）：

| 字段 | 取值 | 默认 | 说明 |
| --- | --- | --- | --- |
| `id` | 字符串，文件内唯一 | 必填 | 建议 `e` + 毫秒时间戳或随机串；改已有事项时保持原 `id` |
| `type` | `"todo"` 待办 / `"remind"` 提醒 / `"anniv"` 纪念日 / `"memo"` 备忘 | 必填 | 类型 |
| `title` | 字符串 | 必填 | 标题 |
| `cal` | `"solar"` 公历 / `"lunar"` 农历 | `"solar"` | 历法 |
| `date` | `"YYYY-MM-DD"` | 必填 | 公历锚点日期。**周期重复从这一天起算，早于该日不发生**；农历事项这里填对应公历日（`lm` / `ld` 所在的公历日期） |
| `lm` | 1..=12 | — | 农历月（仅 `cal:"lunar"`，农历周月/每年重复需要） |
| `ld` | 1..=30 | — | 农历日（仅 `cal:"lunar"`） |
| `time` | `"HH:MM"`（24 小时制，如 `"09:00"`）或 `""` | `""` | 空串 = 全天，到 `defaultTime`（`config.json` 的 `default_time`）时提醒 |
| `remind` | `"none"` / `"popup"` 弹窗 / `"sound"` 响铃 / `"both"` 弹窗+响铃 | `"none"` | 到点提醒方式 |
| `repeat` | 见下表 | `{"kind":"none"}` | 周期规则 |
| `note` | 字符串 | `""` | 备注（支持 `\n` 换行，界面内多行显示与自动折行） |
| `done` | 对象：`"YYYY-MM-DD" → Unix 毫秒` | `{}` | 待办按次完成记录：某天已勾选完成就有对应键（值可写当前毫秒时间戳）。重复待办每个发生日独立；删除键 = 取消完成 |

`repeat` 周期规则（`kind` 必填）：

| 规则 | 写法 | 说明 |
| --- | --- | --- |
| 不重复 | `{"kind":"none"}` | 只在 `date` 当天发生 |
| 每天 | `{"kind":"daily"}` | `date` 之后每天 |
| 每 N 天 | `{"kind":"everyN","n":2}` | `n` 为间隔天数（≥2 更符合界面；0/1 也按至少 1 天处理），从 `date` 起每 N 天 |
| 每周 | `{"kind":"weekly","weekdays":[1,3,5]}` | 星期编号 **0=周日，1=周一，…，6=周六**；从 `date` 起生效 |
| 每月 | `{"kind":"monthly","day":15}` | 公历：每月 `day` 号（当月没有 31 号时顺延到月末）；农历（`cal:"lunar"`）：用事件的 `ld`，忽略该字段 |
| 每年 | `{"kind":"yearly"}` | 公历按 `date` 的月日（2 月 29 日在平年按 2 月 28 日）；农历按 `lm`/`ld`，忽略闰月 |
| 每小时 | `{"kind":"hourly","minute":0,"from":7,"to":23}` | 每天 `from`..`to` 时（含端点）的每点 `minute` 分提醒 |

其他约定：

- 农历每年 / 每月重复忽略闰月；农历「三十」在小月按廿九触发。
- 纪念日通常 `type:"anniv"` + `repeat:{"kind":"yearly"}`，`date` 填原始纪念日（例如 `"2020-12-30"`，这样能显示周年数；但早于 `date` 不发生，补录历史纪念日时这样写）。
- 全天待办想提醒：`time:""` + `remind:"popup"`，到 `default_time` 提醒。
- 同一文件内 `id` 不要重复；不确定就生成新的时间戳 id。

## 4. `config.json` 结构

```json
{
  "mode": "auto",
  "city": null,
  "auto_start": true,
  "theme": "system",
  "layout": "auto",
  "events_enabled": true,
  "chime": {
    "on": false,
    "from": 7,
    "to": 23,
    "minute": 0,
    "sound": "chime",
    "file": "",
    "files": []
  },
  "default_time": "09:00",
  "tray_icon": true,
  "custom_base": null,
  "skin": "default",
  "skin_file": null,
  "skin_images": [],
  "skin_level": 2,
  "skin_level_pct": 50,
  "accent_preset": "default",
  "style_colors": {},
  "style_text_size": 100,
  "style_bg_alpha": 100,
  "style_card_alpha": 100,
  "glass": false
}
```

| 字段 | 取值 | 说明 |
| --- | --- | --- |
| `mode` | `"auto"` 自动定位 / `"city"` 指定城市 | 天气位置模式 |
| `city` | `null` 或 `{"name":"北京","lat":39.9042,"lon":116.4074,"geo":false}` | `mode:"city"` 时使用的城市，`geo` 可省略 |
| `auto_start` | `true` / `false` / `null` | 开机自启（`null` = 未设置，按开启处理） |
| `tray_icon` | `true` / `false` / `null` | 是否显示系统托盘图标（默认 `true`；隐藏后仍可用任务栏时钟左键/右键菜单，或再次双击桌面快捷方式弹出日历） |
| `theme` | `"system"` 自动（跟随系统深浅）/ `"light"` 浅色 / `"dark"` 深色 / `"custom"` 自定义样式 | 外观模式（`custom` 时明暗基准取 `custom_base`；旧写法 `"auto"` 加载时自动归一为 `"system"`） |
| `custom_base` | `"system"` / `"light"` / `"dark"` 或 `null` | 自定义样式模式下沿用的明暗基准（`null` 按 `"system"`；界面进入自定义时自动写入当前明暗） |
| `layout` | `"auto"` / `"portrait"` 竖版 / `"landscape"` 左右 | 面板布局；`auto` = 屏幕高度不足时自动左右 |
| `skin` | `"default"` 默认 / `"custom"` 启用自定义背景图 | 是否启用自定义背景图（`custom` = 用 `skin_file` 的图片作底；9 套预设配色已改由 `accent_preset` 控制，旧配置把预设名写进 `skin` 的会在加载/重载时自动迁移到 `accent_preset` 并置回 `default`） |
| `skin_file` | 图片绝对路径或 `null` | `skin:"custom"` 时使用的背景图（界面「设置 → 外观 → 自定义背景图」会自动复制图片到 `skins/` 目录并写入此字段） |
| `accent_preset` | `"default"` 经典 / `"vermilion"` 朱砂红 / `"celadon"` 青瓷 / `"ink"` 墨蓝 / `"lavender"` 暮紫 / `"amber"` 琥珀 / `"sakura"` 樱粉 / `"ocean"` 碧涛 / `"sandalwood"` 檀木 | 9 套预设颜色（独立于外观模式，浅/深外观各有对应明暗方案；界面为「设置 → 外观 → 预设颜色」9 个色点） |
| `skin_images` | 图片绝对路径数组（最多 6 张） | 自定义背景图图库：界面「设置 → 外观 → 自定义背景图」每添加一张图片自动复制到 `skins/` 并加入此数组，点击缩略图切换背景、右上角 × 从图库删除；最多 6 张，超出会被忽略 |
| `skin_level` | `0..4` 整数或 `null` | 自定义图片背景浓度旧档位（兼容保留：`0` 最淡雅 → `4` 最清晰鲜艳；新写入优先用 `skin_level_pct`） |
| `skin_level_pct` | `0..100` 整数或 `null` | 自定义图片背景浓度百分比（`0` 最淡雅底衬最厚 → `100` 图片最清晰鲜艳；界面为可拖拽滑块，默认 `50`；开启液态玻璃后同时控制磨砂模糊强度：`0` 全磨砂毛玻璃 → `100` 原图清晰玻璃） |
| `glass` | `true` / `false` | 材质·液态玻璃特效（默认 `false`）：主面板（整窗水面光泽 + 时间天气 / 日历 / 黄历卡片）、设置页、记事窗口与提醒弹窗、天气悬停卡与详情弹窗全部切换为磨砂玻璃 + 镜面高光质感，独立于外观模式与背景图，可搭配任意预设颜色或自定义图片（搭配自定义图片时，由 `skin_level_pct` 控制磨砂模糊强度：0 全磨砂 → 100 原图清晰玻璃） |
| `style_colors` | 对象：键 `h1` 一级标题 / `h2` 二级标题 / `body` 正文 / `accent` 强调文字 / `special` 特殊标记 / `muted` 弱化文字，值 `"#RRGGBB"` 或 `"#RRGGBBAA"`（删键或留空对象 = 跟随主题） | 自定义文字角色颜色；写入后外观模式自动进入 `custom`（`custom_base` 沿用当前明暗），删掉覆盖项回到 `accent_preset` 预设色；旧的 `style_text_tone` 已移除，加载时忽略 |
| `style_text_size` | `90..115` 整数或 `null` | 外观·文字大小百分比（默认 `100`；界面为拖拽滑块；仅自定义外观模式生效，切回标准模式后保留但不生效） |
| `style_bg_alpha` | `0..100` 整数或 `null` | 外观·页面背景透明度百分比（默认 `100` = 原样，越低主界面与设置页底板越透出桌面；仅自定义外观模式生效） |
| `style_card_alpha` | `0..100` 整数或 `null` | 外观·卡片透明度百分比（每一张卡片 / 模块的底色，默认 `100` = 原样，越低越透；可与液态玻璃、背景图叠加；仅自定义外观模式生效） |
| `events_enabled` | `true` / `false` | 是否启用「记事」插件（关闭时不加载插件 DLL；发信号、重载配置或重启后热切换） |
| `chime` | 见下 | 整点报时与提醒音色（宿主独立维护，插件关闭也生效） |
| `default_time` | `"HH:MM"` 或 `null` | 新建未填具体时间的事项默认提醒时刻；`null` 按 `"09:00"`（设置界面不单独展示） |

`chime` 子字段：

| 字段 | 取值 | 说明 |
| --- | --- | --- |
| `on` | `true`/`false` | 是否开启整点报时 |
| `from` / `to` | 0..=23 / 1..=24（`to` 需大于 `from`） | 报时时段（含端点） |
| `minute` | 0..=59 | 每小时第几分钟报时 |
| `sound` | `"chime"` 清脆钟声 / `"bell"` 叮咚 / `"wood"` 木质轻敲 / `"custom"` 自定义音频 | 音色 |
| `file` | 本地音频路径（mp3/wav 等） | `sound:"custom"` 时使用的文件 |
| `files` | 字符串数组 | 可选的自定义音频路径列表 |

改配置的稳妥做法：先完整读取 `config.json`，只改目标字段，再原样写回。用 `zhishi_notes.py config set` 修改会自动发信号立即生效；直接手改 JSON 后需发送 `notify` 信号、重启日历，或告知用户在「设置 → 功能」点「重载配置」按钮。

## 5. 附带脚本 `scripts/zhishi_notes.py`

Python 3（仅标准库），所有子命令都支持 `--data-dir DIR` 覆盖数据目录：

```bash
python scripts/zhishi_notes.py path                          # 显示数据目录与文件是否存在
python scripts/zhishi_notes.py validate                      # 校验 notes.json / config.json
python scripts/zhishi_notes.py list                          # 列出全部记事
python scripts/zhishi_notes.py list --date 2026-12-25       # 只看锚点日期为当天的记事（重复展开以程序内为准）
python scripts/zhishi_notes.py add --title "交房租" --type todo --date 2026-12-25 --time 09:00 \
       --remind both --repeat monthly --day 25 --note "每月自动转给房东"
python scripts/zhishi_notes.py update ID [--title ...] [--date ...] [--time ...] [--remind ...] [--note ...]
python scripts/zhishi_notes.py delete ID
python scripts/zhishi_notes.py done ID [--date 2026-12-25] [--undo]
python scripts/zhishi_notes.py config show
python scripts/zhishi_notes.py config set theme=dark layout=portrait events_enabled=true default_time=08:30
python scripts/zhishi_notes.py notify                        # 手动改完 JSON 后主动通知日历立即重载（写操作已默认自动通知）
```

`add` / `update` / `delete` / `done` / `config set` 成功后默认会自动发送重载通知，无需再手动跑 `notify`；加全局参数 `--no-notify` 可关闭这一行为。

`add` / `update` 的 `--repeat` 取值：`none|daily|everyN|weekly|monthly|yearly|hourly`，配套参数：
`--n N`（everyN）、`--weekdays 1,3,5`（weekly）、`--day D`（monthly 公历日）、`--minute M --from H --to H`（hourly）；
农历用 `--cal lunar --lm 12 --ld 2`。`config set` 的值按 JSON 解析（`true/false/null/数字`），解析失败按字符串处理；`city` 可用 `city=北京` 或 JSON 对象。

脚本会原子写入（临时文件 + 替换）、保留未修改字段，并在写入前做基本校验；也可以完全不用脚本，直接按上面的结构编辑 JSON。

## 6. 常见任务

**添加“每周一 14:30 项目周会，弹窗+响铃”**

```json
{
  "id": "e1766800000001", "type": "remind", "title": "项目周会",
  "cal": "solar", "date": "2026-12-28", "time": "14:30",
  "remind": "both", "repeat": { "kind": "weekly", "weekdays": [1] }, "note": ""
}
```

**添加农历每年生日（腊月初二，弹窗提醒，全天）**

```json
{
  "id": "e1766800000002", "type": "anniv", "title": "奶奶生日",
  "cal": "lunar", "date": "2027-01-09", "lm": 12, "ld": 2,
  "time": "", "remind": "popup", "repeat": { "kind": "yearly" }, "note": "提前订蛋糕"
}
```

**添加一次性待办（无提醒）**

```json
{
  "id": "e1766800000003", "type": "todo", "title": "提交报销单",
  "cal": "solar", "date": "2026-12-30", "time": "", "remind": "none",
  "repeat": { "kind": "none" }, "note": ""
}
```

**关闭记事插件**：`config.json` 里把 `"events_enabled"` 改为 `false`（或让用户在 设置 → 功能 里关；用 `config set events_enabled=false` 会自动通知立即卸载）。
**切换深色外观 / 指定城市**：改 `theme` / `mode` + `city`（用 `config set` 改会自动通知生效；直接改 JSON 文件记得再执行一次 `zhishi_notes.py notify` 或 `zhishi-calendar.exe --reload`）。

## 7. 用 AI 调整外观（配色 / 文字 / 透明度 / 玻璃 / 背景图）

外观相关的字段都能用 `zhishi_notes.py config set` 直接改，写完自动通知日历立即生效（无需重启）：

| 想做的事 | 命令示例 |
| --- | --- |
| 切换外观模式 | `config set theme=dark`（`system` 跟随系统 / `light` 浅色 / `dark` 深色 / `custom` 自定义） |
| 换一套预设配色（9 套） | `config set accent_preset=ocean`（`default` 经典 / `vermilion` 朱砂红 / `celadon` 青瓷 / `ink` 墨蓝 / `lavender` 暮紫 / `amber` 琥珀 / `sakura` 樱粉 / `ocean` 碧涛 / `sandalwood` 檀木） |
| 改文字角色颜色 | `config set 'style_colors={"accent":"#FF8800","h2":"#3366FFCC"}'`（角色 `h1`/`h2`/`body`/`accent`/`special`/`muted`，值 `#RRGGBB` 或 `#RRGGBBAA`） |
| 只改其中一两个角色色 | 先 `config show` 取现有 `style_colors`，改完**整表**写回 |
| 文字大小 | `config set style_text_size=110`（`90..115`，默认 `100`） |
| 页面背景透明度 | `config set style_bg_alpha=70`（`0..100`，`100` = 原样，越低越透出桌面） |
| 卡片透明度 | `config set style_card_alpha=75`（`0..100`，每张卡片的底色透明度） |
| 开启 / 关闭液态玻璃 | `config set glass=true` |
| 换自定义背景图 | `config set skin=custom skin_file="D:\Pictures\bg.png"`（绝对路径且文件存在；`skin_level_pct=80` 调浓度 `0..100`） |
| 图库加图 / 换图 | `config set skin_images='["D:\Pictures\a.png","D:\Pictures\b.png"]' skin=custom skin_file="D:\Pictures\b.png"`（最多 6 张） |
| 切回标准外观 | `config set theme=light`（自定义项保留但不生效） |

要点：

- **只写 `style_colors` / `style_text_size` / `style_bg_alpha` / `style_card_alpha` 时自动进入 `custom` 外观模式**：沿用当前主题的明暗基准（`light`/`dark`/`system`）并写回 `theme` 与 `custom_base`；同一条命令里显式写了 `theme` 则以 `theme` 为准（例如 `config set theme=light` 退出自定义）。
- `style_colors` 是**整表覆盖**：写入时请带上所有想保留的键；写 `{}`（或删掉某个键）= 对应角色回到 `accent_preset` 预设色。
- 背景图可指向任意存在的绝对路径；界面里上传的图片会被复制到 `data\skins\` 再写入。`glass=true` 可独立生效，搭配 `skin=custom` + `skin_level_pct` 效果最佳。
- 例：一键「极光暗色玻璃」：
  `python scripts/zhishi_notes.py config set theme=dark glass=true accent_preset=ocean skin=custom skin_file="D:\Pictures\aurora.jpg" skin_level_pct=80`
