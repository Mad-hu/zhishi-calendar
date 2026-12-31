#!/usr/bin/env python3
"""生成 GitHub Release 正文（Markdown）。

内容组成：
1. 本版本一句话亮点 + 重点速览（来自 HIGHLIGHTS，未配置时自动退化为 CHANGELOG 首条摘要）；
2. 最新界面预览图（使用 tag 对应的 raw.githubusercontent.com 绝对地址，确保 Release 页能正常显示）；
3. 下载、安装/升级与数据说明（自动更新、SmartScreen、SHA256 校验、数据目录位置与迁移、AI skills）；
4. CHANGELOG.md 中该版本的完整变更明细。

用法：python tools/release_notes.py --tag v1.1.8 --out dist/release-notes.md
"""
from __future__ import annotations

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "Mad-hu/zhishi-calendar"

# 各版本重点速览（按版本号配置；新加版本时补充一段即可，未配置的版本自动取 CHANGELOG 小节正文）
HIGHLIGHTS: dict[str, list[str]] = {
    "1.3.0": [
        "**「设置 → 外观」五合一改版**：外观模式（自动 / 浅色 / 深色 / 自定义）+ **9 套预设颜色**色点、**6 类文字角色色块**（一级标题 / 二级标题 / 正文 / 强调文字 / 特殊标记 / 弱化文字）与自由**颜色选择器**（明度-饱和度方块、色相条、透明度条、HEX / 透明度输入、跟随主题）、**文字大小**（90%～115%）、**自定义背景图图库**（最多 6 张，可切换 / 删除）与**浓度滑块**、**页面 / 卡片透明度**滑块，全部集中在一页；标准模式下改动任意自定义项自动进入「自定义」，切回标准模式自定义保留不生效。",
        "**液态玻璃特效，效果非常惊艳**：一键开启全局磨砂玻璃 + 镜面高光（主面板整窗水面光泽、各卡片、设置页与颜色选择器、记事窗口与提醒弹窗、天气卡片与详情弹窗），卡片高光跟随鼠标；搭配自定义背景图时，浓度滑块让画面在全磨砂毛玻璃（0%）与原图清晰玻璃（100%）之间平滑过渡，极光山湖透出来像水滴浮在水面上。",
        "**自定义背景图下的可读性补偿**：开启自定义背景后，次级 / 弱化文字与非本月日期自动向高对比端调整（暗色提亮、浅色压暗），在明亮图片区域也清晰可读；同时修复上传换图报「文件被占用」的问题，每次上传生成独立新文件并延迟清理旧副本。",
        "**AI 工具完整控制外观**：`zhishi_notes.py config set` 支持 `accent_preset`、`style_colors`、`custom_base`、`style_text_size`、`style_bg_alpha`、`style_card_alpha`、`skin`、`skin_images`、`skin_level_pct`、`glass` 等；只写文字色 / 字号 / 透明度会自动进入 `custom` 模式并沿用当前明暗基准，写完自动通知日历立即生效；`SKILL.md` 新增「用 AI 调整外观」命令表与示例。",
        "**配置自动迁移 + 质量加固**：旧 `skin` 预设名自动迁移到 `accent_preset` 且不覆盖已设置的新预设，旧 `theme:\"auto\"` 归一为 `system`，`style_colors` 外部整表覆盖 / `null` 清空；修复颜色选择器透明度输入光标错位、文字缩放时字间距测量不一致等问题；单测 29+4、离屏冒烟 105 态、真实进程 E2E 20 场景全部通过。",
    ],
    "1.2.0": [
        "**全新品牌 Logo「知中藏时」**：朱砂红渐变方底 + 米色记事纸卡，左侧「矢」旁、右侧「口」内嵌「时」字，一眼点题「知时 · 日历记事」；托盘、exe、安装包与「设置 → 关于」统一为同一套矢量标识。",
        "**真·透明圆角窗口，Win10 / Win11 一致**：主面板、记事窗口与到点提醒统一改用 DirectComposition 逐像素透明圆角（10px 半径），圆角外像素 alpha=0 真透明，不再出现圆角描边四角露尖，叠加 1px 圆角细描边，浅色壁纸上边界清晰分明。",
        "**皮肤系统：5 套内置主题色 + 自定义图片皮肤**：「设置 → 皮肤」提供经典 / 朱砂红 / 青瓷 / 墨蓝 / 暮紫 5 套色卡（与深/浅外观自动搭配），支持上传本地图片（PNG / JPG / BMP / WebP 等）作为面板、记事窗背景，提供「淡雅 → 原图感」5 档背景图浓度自由平衡美观与文字可读性，选择自动保存。",
        "**标题栏快捷换肤入口**：主面板顶部设置齿轮左侧新增常驻调色盘图标，一键直达「设置 → 皮肤」。",
        "**AI 工具同步支持换肤**：`zhishi_notes.py config set` 新增 `skin`（预设 id / `custom`）与 `skin_level`（0..4）字段校验与自动重载广播。",
        "**细节修复与加固**：修复圆角描边在 Win10 四角出尖、文件选择框触发主面板失焦收起吞掉对话框、上传临时 `.part` 文件被旧副本清理误删导致自定义图片上传失败等问题；发布门禁与 E2E 覆盖快捷皮肤入口与皮肤重载。",
    ],
    "1.1.8": [
        "**全新「记事」插件（默认关闭，按需启用不占内存）**：待办 / 提醒 / 纪念日 / 备忘四类事项，支持农历日期与 6 种周期重复（每天、每 N 天、每周、每月、每年、每小时），待办按次勾选完成。日历格子右上角显示未完成数徽标，悬停日期可预览当天事项摘要，双击日期或点击徽标直接新建。",
        "**到点提醒弹窗 + 整点报时**：独立置顶提醒弹窗（直角卡片），支持「稍后 10 分钟 / 完成 / 知道了」、弹窗+响铃、Windows 系统通知；整点报时可设时段与分钟，内置清脆钟声 / 叮咚 / 木质轻敲三种音色，支持本地自定义音频（mp3/wav/m4a）与试听/停止。",
        "**中文输入丝滑不卡 + 完整编辑体验**：修复中文输入法组字期间消息循环被垂直同步 Present 阻塞的问题（按键响应从约 16ms 降到 1ms 以内）；输入框支持空格、退格/Delete、Ctrl+A/C/X/V、选区高亮与拖拽、备注多行自动折行与回车换行（粘贴保留换行）。",
        "**数据目录开放 + 原生 AI skills**：设置与记事改为程序目录旁 `data\\` 下的普通 JSON（`config.json` / `notes.json`），外部修改约 1 秒热加载生效；附赠 `skills/zhishi-calendar/SKILL.md` 与 Python 读写脚本 `zhishi_notes.py`，可直接交给其他 AI 工具读写记事和自定义配置。",
        "**界面与交互打磨**：设置页改为右上角关闭；标题栏新增「记事」入口；记事列表四类事项专属图标（清单 / 铃铛 / 爱心 / 折角便签）与标签、按钮分层布局；弹窗与列表细节同步优化。",
    ],
    "1.1.9": [
        "**系统托盘图标可自由开关**：「设置 → 常规设置 → 显示托盘图标」（对应 `config.json` 的 `tray_icon`）一键显示/隐藏，立即生效并持久保存。隐藏后左键点任务栏时钟照样弹日历、右键点任务栏时钟照样进「设置… / 退出」菜单，再次双击桌面快捷方式也能打开；托盘悬停提示改为显示真实版本号。",
        "**外部改文件：0 后台轮询，三种清晰生效方式**：彻底移除后台每秒检查文件与「自动热加载」开关，只保留 ① 外部发信号立即重载 ② 界面手动重载 ③ 重启生效。AI 或脚本用 `zhishi_notes.py` 写完待办/配置会**自动发送系统广播信号 `ZhishiCalendarReload`**，日历毫秒级重读（多实例同时运行也不漏）；手动改完 JSON 也可跑 `zhishi_notes.py notify` 或 `zhishi-calendar.exe --reload` 主动通知。",
        "**「重载配置」与「重载待办数据」各自独立**：「设置 → 功能」新增两个独立固定宽按钮，分别只重读 `config.json` 系统设置（外观、布局、城市、开关）或只重读 `notes.json` 待办数据并刷新徽标，互不串扰，点击带蓝色对勾反馈。",
        "**「设置 → 功能」页全新编排 + 横版双列适配**：收敛为「记事插件」「报时与提醒」「重载与数据目录」三张干净卡片，去掉外部游离文字和重复标签；竖版单列一屏看完，横版（左右布局）自动分为左右两列，左列记事与报时、右列重载与数据目录。移除冗余的已加载/条数状态与「全天提醒时刻」入口（新建提醒默认 09:00）；报时关闭时子项整体置灰不可点；自定义音色标签统一换行省略、删除二次确认，长数据目录单行省略号显示。",
        "**细节修复与严格质量门禁**：`9+` 未完成徽标胶囊收紧尺寸，不再蹭到下方两位日期数字右上角；报时试听中关闭报时会立即停止播放。本版起强制引入 Code Review + 真实鼠标键盘 E2E 测试 + 发布签核门禁（未通过不得上线）。",
    ],
}


def changelog_section(version: str) -> str:
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8").replace("\r\n", "\n")
    m = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## \[|\Z)", text, re.S | re.M)
    if not m:
        raise SystemExit(f"CHANGELOG.md 中找不到 [{version}] 小节")
    return m.group(1).strip()


def build(tag: str) -> str:
    version = tag.lstrip("v")
    body = changelog_section(version)
    raw_base = f"https://raw.githubusercontent.com/{REPO}/{tag}/docs/screenshots"
    rel_base = f"https://github.com/{REPO}/releases/tag/{tag}"

    highlights = HIGHLIGHTS.get(version)
    if highlights:
        highlights_md = "\n".join(f"- {h}" for h in highlights)
    else:
        highlights_md = "\n".join(l for l in body.splitlines() if l.startswith("- "))[:1200] or "详见下方完整变更明细。"

    gallery_md = f"""
**外观与液态玻璃（v1.3.0 焕新）**

| 设置 → 外观（模式 · 预设颜色 · 文字 · 背景图 · 材质 · 透明度） | 文字颜色选择器 | 液态玻璃 + 自定义背景（竖版） |
| :---: | :---: | :---: |
| <img src="{raw_base}/settings-appearance.png" width="235"> | <img src="{raw_base}/color-picker.png" width="235"> | <img src="{raw_base}/main-glass.jpg" width="235"> |

| 液态玻璃 + 外观页 | 液态玻璃 + 自定义背景（横版） | 浅色 / 深色主面板 |
| :---: | :---: | :---: |
| <img src="{raw_base}/appearance-glass.jpg" width="235"> | <img src="{raw_base}/landscape-glass.jpg" width="235"> | <img src="{raw_base}/main.png" width="115"> <img src="{raw_base}/main-dark.png" width="115"> |

**记事与提醒**

| 记事列表（四类专属图标 / 状态标签） | 新建记事（多行备注自动折行） | 圆角提醒弹窗 |
| :---: | :---: | :---: |
| <img src="{raw_base}/events-list.png" width="235"> | <img src="{raw_base}/events-edit.png" width="235"> | <img src="{raw_base}/reminder-popup.png" width="235"> |

**布局、设置与天气**

| 横版左右布局 | 设置 · 功能 | 关于页（新 Logo / 自动更新） | 天气详情 |
| :---: | :---: | :---: | :---: |
| <img src="{raw_base}/landscape.png" width="235"> | <img src="{raw_base}/settings-features.png" width="235"> | <img src="{raw_base}/about.png" width="235"> | <img src="{raw_base}/weather-detail.png" width="235"> |
"""

    guide_md = f"""
## 下载与安装

- **`ZhishiCalendar-{version}-Setup-x64.exe`（推荐）**：安装版，支持开始菜单/桌面快捷方式与后台自动更新；装完启动后照常使用。
- **`ZhishiCalendar-{version}-windows-x64.zip`**：便携版，解压即用（内含 `zhishi-calendar.exe`、`zhishi_clock.dll`、`plugins/zhishi-events.dll` 与 `skills/`）。
- **从旧版升级**：已在运行的旧版可在「设置 → 关于 → 软件更新」点击「立即更新」，或先退出托盘旧进程再运行新 `Setup`。安装不会覆盖 `data/` 里的配置和记事。
- 程序未做代码签名，首次运行如触发 SmartScreen，选择「更多信息 → 仍要运行」；各附件 SHA-256 校验值见 `SHA256SUMS.txt`。

## 数据文件与 AI 工具说明（重要）

- **数据目录**：默认在程序目录旁的 `data/`（安装版即 `%LOCALAPPDATA%\\Programs\\ZhishiCalendar\\data\\`；程序目录不可写时回退 `%APPDATA%\\ZhishiCalendar`）。首次运行会自动从旧位置复制 `config.json` 与旧插件记事数据，旧文件保留不删。
- **手动改 / AI 改**：`config.json`（设置）和 `notes.json`（记事）都是普通 UTF-8 JSON（不用 JSON5：程序保存设置会整体重写，注释留不住，字段说明都写进了 `SKILL.md`）。程序运行中修改约 1 秒内热加载生效；只写部分配置字段也会与现有配置合并。改坏 JSON 不会导致崩溃或丢数据，程序会保留内存数据并在覆盖前备份为 `*.external.bak`。
- **给其他 AI 工具用**：把包内 `skills/zhishi-calendar/SKILL.md` 交给 Claude Code / Cursor / WorkBuddy 等工具即可；也可直接用 `python skills/zhishi-calendar/scripts/zhishi_notes.py --help` 进行增删改查与配置修改。在「设置 → 功能」页可一键「打开数据目录」「AI 技能说明」。
- 发布页面与自动更新清单：[Release {tag}]({rel_base})
"""
    try:
        ver_tuple = tuple(int(x) for x in version.split("-")[0].split(".")[:3])
    except ValueError:
        ver_tuple = (0, 0, 0)
    if ver_tuple >= (1, 1, 9):
        old_hot = "- **手动改 / AI 改**：`config.json`（设置）和 `notes.json`（记事）都是普通 UTF-8 JSON（不用 JSON5：程序保存设置会整体重写，注释留不住，字段说明都写进了 `SKILL.md`）。程序运行中修改约 1 秒内热加载生效；只写部分配置字段也会与现有配置合并。改坏 JSON 不会导致崩溃或丢数据，程序会保留内存数据并在覆盖前备份为 `*.external.bak`。"
        new_hot = "- **手动改 / AI 改（本版起默认 0 后台轮询）**：`config.json` 和 `notes.json` 都是普通 UTF-8 JSON。外部修改后通过三条途径生效：**① 发信号**（`python skills/zhishi-calendar/scripts/zhishi_notes.py notify` 或 `zhishi-calendar.exe --reload`，用脚本 `add`/`update`/`delete`/`done`/`config set` 写数据会**自动发信号**，日历立即重载配置与待办）；**② 界面手动重载**（「设置 → 功能」分别点「重载配置」或「重载待办数据」，只加载对应文件）；**③ 重启日历**。若手改后未重载就先在界面里改其它设置，界面保存会覆盖未加载的手改内容，请先重载。改坏 JSON 不会崩溃，会保留内存数据并在覆盖前备份为 `*.external.bak`。"
        if old_hot in guide_md:
            guide_md = guide_md.replace(old_hot, new_hot, 1)
    return f"# 知时日历 {tag}\n\n{highlights_md}\n\n## 界面预览\n{gallery_md}\n## 完整更新明细\n\n{body}\n{guide_md}\n"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tag", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    text = build(args.tag)
    out.write_text(text, encoding="utf-8", newline="\n")
    print(f"release notes written: {out} ({len(text)} chars)")


if __name__ == "__main__":
    main()
