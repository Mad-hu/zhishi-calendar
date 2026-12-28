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
    "1.1.8": [
        "**全新「记事」插件（默认关闭，按需启用不占内存）**：待办 / 提醒 / 纪念日 / 备忘四类事项，支持农历日期与 6 种周期重复（每天、每 N 天、每周、每月、每年、每小时），待办按次勾选完成。日历格子右上角显示未完成数徽标，悬停日期可预览当天事项摘要，双击日期或点击徽标直接新建。",
        "**到点提醒弹窗 + 整点报时**：独立置顶提醒弹窗（直角卡片），支持「稍后 10 分钟 / 完成 / 知道了」、弹窗+响铃、Windows 系统通知；整点报时可设时段与分钟，内置清脆钟声 / 叮咚 / 木质轻敲三种音色，支持本地自定义音频（mp3/wav/m4a）与试听/停止。",
        "**中文输入丝滑不卡 + 完整编辑体验**：修复中文输入法组字期间消息循环被垂直同步 Present 阻塞的问题（按键响应从约 16ms 降到 1ms 以内）；输入框支持空格、退格/Delete、Ctrl+A/C/X/V、选区高亮与拖拽、备注多行自动折行与回车换行（粘贴保留换行）。",
        "**数据目录开放 + 原生 AI skills**：设置与记事改为程序目录旁 `data\\` 下的普通 JSON（`config.json` / `notes.json`），外部修改约 1 秒热加载生效；附赠 `skills/zhishi-calendar/SKILL.md` 与 Python 读写脚本 `zhishi_notes.py`，可直接交给其他 AI 工具读写记事和自定义配置。",
        "**界面与交互打磨**：设置页改为右上角关闭；标题栏新增「记事」入口；记事列表四类事项专属图标（清单 / 铃铛 / 爱心 / 折角便签）与标签、按钮分层布局；弹窗与列表细节同步优化。",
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
**记事与提醒（v1.1.8 全新能力）**

| 记事列表（四类专属图标 / 状态标签） | 新建记事（多行备注自动折行） |
| :---: | :---: |
| <img src="{raw_base}/events-list.png" width="380"> | <img src="{raw_base}/events-edit.png" width="380"> |

**主面板与布局**

| 竖版主面板 · 浅色 | 竖版主面板 · 深色 | 横版左右布局 |
| :---: | :---: | :---: |
| <img src="{raw_base}/main.png" width="235"> | <img src="{raw_base}/main-dark.png" width="235"> | <img src="{raw_base}/landscape.png" width="235"> |

**弹窗、设置与天气**

| 直角提醒弹窗 | 设置 · 功能（插件 / 报时 / 数据目录） | 天气详情 |
| :---: | :---: | :---: |
| <img src="{raw_base}/reminder-popup.png" width="300"> | <img src="{raw_base}/settings-features.png" width="235"> | <img src="{raw_base}/weather-detail.png" width="235"> |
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
