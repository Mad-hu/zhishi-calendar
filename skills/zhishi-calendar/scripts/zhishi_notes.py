#!/usr/bin/env python3
"""知时日历（ZhishiCalendar）数据读写小工具（Python 3 标准库，无第三方依赖）。

读取 / 修改数据目录里的 notes.json（记事数据）与 config.json（设置），
供其他 AI 工具或命令行使用；字段说明见同目录上级的 SKILL.md。

用法示例：
    python zhishi_notes.py path
    python zhishi_notes.py validate
    python zhishi_notes.py list
    python zhishi_notes.py add --title "交房租" --type todo --date 2026-12-25 --time 09:00 --remind both --repeat monthly --day 25
    python zhishi_notes.py update e1 --title "新标题"
    python zhishi_notes.py done e1 --date 2026-12-25
    python zhishi_notes.py delete e1
    python zhishi_notes.py config show
    python zhishi_notes.py config set theme=dark layout=portrait events_enabled=true
所有子命令均支持 --data-dir DIR（或在环境变量 ZHISHI_DATA 指定数据目录）。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from datetime import datetime
from pathlib import Path

TYPES = ("todo", "remind", "anniv", "memo")
REMINDS = ("none", "popup", "sound", "both")
CALS = ("solar", "lunar")
REPEATS = ("none", "daily", "everyN", "weekly", "monthly", "yearly", "hourly")
SOUNDS = ("chime", "bell", "wood", "custom")
TYPE_LABEL = {"todo": "待办", "remind": "提醒", "anniv": "纪念日", "memo": "备忘"}
REPEAT_LABEL = {
    "none": "不重复",
    "daily": "每天",
    "everyN": "每N天",
    "weekly": "每周",
    "monthly": "每月",
    "yearly": "每年",
    "hourly": "每小时",
}
WEEK_LABEL = "日一二三四五六"
QUICK_CITIES = {
    "北京": (39.9042, 116.4074),
    "上海": (31.2304, 121.4737),
    "广州": (23.1291, 113.2644),
    "深圳": (22.5431, 114.0579),
    "杭州": (30.2741, 120.1551),
    "成都": (30.5728, 104.0668),
}

RE_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
RE_TIME = re.compile(r"^([01]?\d|2[0-3]):[0-5]\d$")


# ---------------------------------------------------------------------------
# 数据目录定位（与程序 store::dir() 规则一致）
# ---------------------------------------------------------------------------

def data_dir_candidates() -> list[Path]:
    out: list[Path] = []

    def add(p: Path | None) -> None:
        if p is not None and p not in out:
            out.append(p)

    env = os.environ.get("ZHISHI_DATA")
    if env:
        add(Path(env))
    # 脚本随包位于 <程序目录>/skills/zhishi-calendar/scripts/zhishi_notes.py：
    # 往上 3 级即程序目录，便携 zip 解压版的 data 目录就在这里，优先于默认安装路径。
    try:
        script_root = Path(__file__).resolve().parents[3]
        add(script_root / "data")
    except IndexError:
        pass
    local = os.environ.get("LOCALAPPDATA")
    if local:
        add(Path(local) / "Programs" / "ZhishiCalendar" / "data")
    for key in ("ProgramFiles", "ProgramFiles(x86)"):
        base = os.environ.get(key)
        if base:
            add(Path(base) / "ZhishiCalendar" / "data")
    appdata = os.environ.get("APPDATA")
    if appdata:
        add(Path(appdata) / "ZhishiCalendar")
    add(Path(r"C:\Program Files\ZhishiCalendar\data"))
    return out


def resolve_data_dir(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit)
    if os.environ.get("ZHISHI_DATA"):
        return Path(os.environ["ZHISHI_DATA"])
    # 脚本随应用分发时位于 <程序目录>/skills/zhishi-calendar/scripts/：只要同级 data 已有数据，
    # 或旁边就有 zhishi-calendar.exe（如全新便携版首次运行前），就锁定这个程序的 data 目录，
    # 绝不能因为全局安装目录已有旧数据而串到另一个实例。
    try:
        root = Path(__file__).resolve().parents[3]
        local_data = root / "data"
        if (local_data / "notes.json").is_file() or (local_data / "config.json").is_file():
            return local_data
        if (root / "zhishi-calendar.exe").is_file():
            return local_data
    except IndexError:
        pass

    cands = data_dir_candidates()
    for c in cands:
        if (c / "notes.json").is_file() or (c / "config.json").is_file():
            return c
    # 都没找到数据文件：返回默认安装位置（便于提示用户用 --data-dir 覆盖）
    return cands[0] if cands else Path.cwd() / "data"


def notes_path(d: Path) -> Path:
    return d / "notes.json"


def config_path(d: Path) -> Path:
    return d / "config.json"


def atomic_write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.{os.getpid()}.tmp")
    tmp.write_text(text, encoding="utf-8", newline="\n")
    os.replace(tmp, path)


def default_notes() -> dict:
    return {
        "v": 1,
        "chime": {"on": False, "from": 7, "to": 23, "minute": 0, "sound": "chime"},
        "defaultTime": "09:00",
        "events": [],
    }


def default_config() -> dict:
    return {
        "mode": "auto",
        "city": None,
        "auto_start": None,
        "tray_icon": None,
        "theme": "system",
        "custom_base": None,
        "layout": "auto",
        "events_enabled": False,
        "chime": {
            "on": False,
            "from": 7,
            "to": 23,
            "minute": 0,
            "sound": "chime",
            "file": "",
            "files": [],
        },
        "default_time": None,
        "accent_preset": "default",
        "skin": "default",
        "skin_file": None,
        "skin_images": [],
        "skin_level": 2,
        "skin_level_pct": 50,
        "glass": False,
        "style_colors": {},
        "style_text_size": 100,
        "style_bg_alpha": 100,
        "style_card_alpha": 100,
    }


def load_json(path: Path, fallback: dict) -> dict:
    if not path.is_file():
        return fallback
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except json.JSONDecodeError as e:
        raise SystemExit(f"{path} 不是合法 JSON：{e}（可先修复或用 .bak 备份恢复）")
    if not isinstance(data, dict):
        raise SystemExit(f"{path} 根节点必须是 JSON 对象")
    return data


def save_notes(d: Path, data: dict) -> None:
    errors = validate_notes(data)
    if errors:
        raise SystemExit("notes.json 校验失败，未写入：\n  - " + "\n  - ".join(errors))
    atomic_write(notes_path(d), json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def save_config(d: Path, data: dict) -> None:
    errors = validate_config(data)
    if errors:
        raise SystemExit("config.json 校验失败，未写入：\n  - " + "\n  - ".join(errors))
    atomic_write(config_path(d), json.dumps(data, ensure_ascii=False, indent=2) + "\n")


# ---------------------------------------------------------------------------
# 校验
# ---------------------------------------------------------------------------

def valid_date(s: str) -> bool:
    if not RE_DATE.match(s):
        return False
    try:
        datetime.strptime(s, "%Y-%m-%d")
        return True
    except ValueError:
        return False


def valid_time(s: str) -> bool:
    return s == "" or bool(RE_TIME.match(s))


def validate_event(ev: object, idx: int) -> list[str]:
    errs: list[str] = []
    tag = f"events[{idx}]"
    if not isinstance(ev, dict):
        return [f"{tag} 不是对象"]
    for key in ("id", "type", "title", "date"):
        if key not in ev:
            errs.append(f"{tag} 缺少必填字段 {key}")
    eid = ev.get("id")
    if not isinstance(eid, str) or not eid.strip():
        errs.append(f"{tag}.id 必须是非空字符串")
    if ev.get("type") not in TYPES:
        errs.append(f"{tag}.type 必须是 {'/'.join(TYPES)} 之一")
    if not isinstance(ev.get("title"), str) or not ev.get("title", "").strip():
        errs.append(f"{tag}.title 必须是非空字符串")
    cal = ev.get("cal", "solar")
    if cal not in CALS:
        errs.append(f"{tag}.cal 必须是 solar 或 lunar")
    if not isinstance(ev.get("date"), str) or not valid_date(ev.get("date", "")):
        errs.append(f"{tag}.date 必须是合法的 YYYY-MM-DD")
    if "time" in ev and (not isinstance(ev["time"], str) or not valid_time(ev["time"])):
        errs.append(f"{tag}.time 必须是 HH:MM 或空字符串")
    if ev.get("remind", "none") not in REMINDS:
        errs.append(f"{tag}.remind 必须是 {'/'.join(REMINDS)} 之一")
    if cal == "lunar":
        lm, ld = ev.get("lm"), ev.get("ld")
        if not isinstance(lm, int) or not 1 <= lm <= 12:
            errs.append(f"{tag}.lm（农历月）必须是 1..12 的整数")
        if not isinstance(ld, int) or not 1 <= ld <= 30:
            errs.append(f"{tag}.ld（农历日）必须是 1..30 的整数")
    done = ev.get("done", {})
    if not isinstance(done, dict):
        errs.append(f"{tag}.done 必须是对象（日期 → 毫秒时间戳）")
    else:
        for k, v in done.items():
            if not valid_date(k):
                errs.append(f"{tag}.done 的键 {k!r} 不是 YYYY-MM-DD")
            if not isinstance(v, int):
                errs.append(f"{tag}.done[{k!r}] 必须是整数毫秒时间戳")
    rep = ev.get("repeat", {"kind": "none"})
    if not isinstance(rep, dict) or rep.get("kind") not in REPEATS:
        errs.append(f"{tag}.repeat.kind 必须是 {'/'.join(REPEATS)} 之一")
    else:
        kind = rep["kind"]
        if kind == "everyN":
            n = rep.get("n", 2)
            if not isinstance(n, int) or n < 1 or n > 999:
                errs.append(f"{tag}.repeat.n 必须是正整数（常用 2..99）")
        elif kind == "weekly":
            w = rep.get("weekdays", [])
            if not isinstance(w, list) or any(not isinstance(x, int) or not 0 <= x <= 6 for x in w):
                errs.append(f"{tag}.repeat.weekdays 必须是 0..6 整数数组（0=周日，1=周一…）")
        elif kind == "monthly":
            day = rep.get("day")
            if cal == "solar" and day is not None and (not isinstance(day, int) or not 1 <= day <= 31):
                errs.append(f"{tag}.repeat.day 必须是 1..31 的整数")
        elif kind == "hourly":
            minute = rep.get("minute", 0)
            frm, to = rep.get("from", 7), rep.get("to", 23)
            if not isinstance(minute, int) or not 0 <= minute <= 59:
                errs.append(f"{tag}.repeat.minute 必须是 0..59 的整数")
            for name, val in (("from", frm), ("to", to)):
                if not isinstance(val, int) or not 0 <= val <= 24:
                    errs.append(f"{tag}.repeat.{name} 必须是 0..24 的整数")
            if isinstance(frm, int) and isinstance(to, int) and to <= frm:
                errs.append(f"{tag}.repeat.to 必须大于 from")
    return errs


def validate_notes(data: dict) -> list[str]:
    errs: list[str] = []
    if data.get("v") != 1:
        errs.append("v 必须为 1（数据版本不符会被程序视为无效文件）")
    events = data.get("events")
    if not isinstance(events, list):
        errs.append("events 必须是数组")
        return errs
    seen: set[str] = set()
    for i, ev in enumerate(events):
        errs.extend(validate_event(ev, i))
        if isinstance(ev, dict) and isinstance(ev.get("id"), str):
            eid = ev["id"]
            if eid in seen:
                errs.append(f"events[{i}].id 重复：{eid}")
            seen.add(eid)
    dt = data.get("defaultTime")
    if dt is not None and (not isinstance(dt, str) or not valid_time(dt) or dt == ""):
        errs.append("defaultTime 必须是 HH:MM")
    return errs


def validate_config(data: dict) -> list[str]:
    errs: list[str] = []
    if data.get("mode", "auto") not in ("auto", "city"):
        errs.append("mode 必须是 auto 或 city")
    city = data.get("city")
    if city is not None:
        if not isinstance(city, dict):
            errs.append("city 必须是 null 或对象 {name, lat, lon, geo}")
        else:
            if not isinstance(city.get("name"), str) or not city.get("name", "").strip():
                errs.append("city.name 必须是非空字符串")
            for k in ("lat", "lon"):
                if not isinstance(city.get(k), (int, float)):
                    errs.append(f"city.{k} 必须是数字")
            if "geo" in city and not isinstance(city["geo"], bool):
                errs.append("city.geo 必须是 true/false")
    if data.get("auto_start") is not None and not isinstance(data.get("auto_start"), bool):
        errs.append("auto_start 必须是 true / false / null")
    if data.get("tray_icon") is not None and not isinstance(data.get("tray_icon"), bool):
        errs.append("tray_icon 必须是 true / false / null")
    if data.get("theme", "system") not in ("system", "auto", "light", "dark", "custom"):
        errs.append("theme 必须是 system / light / dark / custom（旧值 auto 等同 system）")
    cb = data.get("custom_base")
    if cb is not None and cb not in ("system", "light", "dark"):
        errs.append("custom_base 必须是 system / light / dark 或 null（自定义样式的明暗基准）")
    ap = data.get("accent_preset")
    if ap is not None and ap not in (
        "default", "vermilion", "celadon", "ink", "lavender", "amber", "sakura", "ocean", "sandalwood"
    ):
        errs.append("accent_preset 必须是 default / vermilion / celadon / ink / lavender / amber / sakura / ocean / sandalwood")
    if data.get("layout", "auto") not in ("auto", "portrait", "landscape"):
        errs.append("layout 必须是 auto / portrait / landscape")
    # skin 现只控制自定义背景图开关（default / custom）；旧的 9 套预设名仍接受，加载时自动迁移到 accent_preset
    if data.get("skin", "default") not in (
        "default", "vermilion", "celadon", "ink", "lavender", "amber", "sakura", "ocean", "sandalwood", "custom"
    ):
        errs.append("skin 必须是 default / custom（旧的预设名 vermilion 等会自动迁移到 accent_preset）")
    if data.get("skin_file") is not None and not isinstance(data.get("skin_file"), str):
        errs.append("skin_file 必须是字符串路径或 null")
    imgs = data.get("skin_images")
    if imgs is not None:
        if not isinstance(imgs, list) or not all(isinstance(x, str) for x in imgs):
            errs.append("skin_images 必须是图片路径字符串数组")
        elif len(imgs) > 6:
            errs.append("skin_images 最多 6 张自定义皮肤图片")
    sl = data.get("skin_level")
    if sl is not None and (isinstance(sl, bool) or not isinstance(sl, int) or not (0 <= sl <= 4)):
        errs.append("skin_level 必须是 0..4 的整数或 null")
    sp = data.get("skin_level_pct")
    if sp is not None and (isinstance(sp, bool) or not isinstance(sp, int) or not (0 <= sp <= 100)):
        errs.append("skin_level_pct 必须是 0..100 的整数或 null")
    if not isinstance(data.get("glass", False), bool):
        errs.append("glass 必须是 true/false")
    style_colors = data.get("style_colors")
    if style_colors is not None:
        role_keys = {"h1", "h2", "body", "accent", "special", "muted"}
        if not isinstance(style_colors, dict):
            errs.append("style_colors 必须是对象（键 h1/h2/body/accent/special/muted，值 #RRGGBB 或 #RRGGBBAA）")
        else:
            import re as _re
            for rk, rv in style_colors.items():
                if rk not in role_keys:
                    errs.append(f"style_colors 不支持的键 {rk}（可用 h1/h2/body/accent/special/muted）")
                elif not isinstance(rv, str) or not _re.fullmatch(r"#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?", rv):
                    errs.append(f"style_colors.{rk} 必须是 #RRGGBB 或 #RRGGBBAA 颜色值")
    st_size = data.get("style_text_size")
    if st_size is not None and (isinstance(st_size, bool) or not isinstance(st_size, int) or not (90 <= st_size <= 115)):
        errs.append("style_text_size 必须是 90..115 的整数或 null（百分比，默认 100）")
    for k in ("style_bg_alpha", "style_card_alpha"):
        v = data.get(k)
        if v is not None and (isinstance(v, bool) or not isinstance(v, int) or not (0 <= v <= 100)):
            errs.append(f"{k} 必须是 0..100 的整数或 null（100=不透明）")
    if not isinstance(data.get("events_enabled", False), bool):
        errs.append("events_enabled 必须是 true/false")
    dt = data.get("default_time")
    if dt is not None and (not isinstance(dt, str) or not valid_time(dt) or dt == ""):
        errs.append("default_time 必须是 HH:MM 或 null")
    ch = data.get("chime", {})
    if not isinstance(ch, dict):
        errs.append("chime 必须是对象")
    else:
        if not isinstance(ch.get("on", False), bool):
            errs.append("chime.on 必须是 true/false")
        for k, lo, hi in (("from", 0, 23), ("to", 1, 24), ("minute", 0, 59)):
            v = ch.get(k)
            if v is not None and (not isinstance(v, int) or not lo <= v <= hi):
                errs.append(f"chime.{k} 必须是 {lo}..{hi} 的整数")
        if ch.get("sound", "chime") not in SOUNDS:
            errs.append("chime.sound 必须是 " + " / ".join(SOUNDS))
        if not isinstance(ch.get("file", ""), str):
            errs.append("chime.file 必须是字符串")
        files = ch.get("files", [])
        if not isinstance(files, list) or any(not isinstance(x, str) for x in files):
            errs.append("chime.files 必须是字符串数组")
    return errs


# ---------------------------------------------------------------------------
# 小工具
# ---------------------------------------------------------------------------

def new_id(events: list[dict]) -> str:
    used = {e.get("id") for e in events if isinstance(e, dict)}
    base = int(time.time() * 1000)
    for i in range(1000):
        cand = f"e{base + i}"
        if cand not in used:
            return cand
    raise SystemExit("无法生成唯一 id")


def today_key() -> str:
    return datetime.now().strftime("%Y-%m-%d")


def repeat_desc(rep: object) -> str:
    if not isinstance(rep, dict):
        return "?"
    kind = rep.get("kind", "none")
    label = REPEAT_LABEL.get(kind, kind)
    if kind == "everyN":
        return f"每{rep.get('n', 2)}天"
    if kind == "weekly":
        wd = rep.get("weekdays", [])
        if wd:
            label += "(" + "".join(WEEK_LABEL[x] if 0 <= x <= 6 else "?" for x in wd) + ")"
        else:
            label += "(未指定星期)"
    if kind == "monthly" and rep.get("day") is not None:
        label += f"({rep['day']}号)"
    if kind == "hourly":
        label += f"({rep.get('from', 7)}-{rep.get('to', 23)}时:{rep.get('minute', 0):02d}分)"
    return label


def build_repeat(args: argparse.Namespace) -> dict:
    kind = args.repeat or "none"
    if kind not in REPEATS:
        raise SystemExit(f"--repeat 必须是 {'/'.join(REPEATS)} 之一")
    if kind == "none":
        return {"kind": "none"}
    if kind == "daily":
        return {"kind": "daily"}
    if kind == "yearly":
        return {"kind": "yearly"}
    if kind == "everyN":
        return {"kind": "everyN", "n": args.n if args.n is not None else 2}
    if kind == "weekly":
        wd: list[int] = []
        if args.weekdays:
            for part in str(args.weekdays).split(","):
                part = part.strip()
                if not part:
                    continue
                try:
                    wd.append(int(part))
                except ValueError:
                    raise SystemExit("--weekdays 需要逗号分隔的数字，如 1,3,5（0=周日，1=周一…）")
        return {"kind": "weekly", "weekdays": sorted(set(wd))}
    if kind == "monthly":
        rep: dict = {"kind": "monthly"}
        if args.day is not None:
            rep["day"] = args.day
        return rep
    # hourly
    return {
        "kind": "hourly",
        "minute": args.minute if args.minute is not None else 0,
        "from": args.from_hour if args.from_hour is not None else 7,
        "to": args.to_hour if args.to_hour is not None else 23,
    }


def cmd_path(d: Path, _args: argparse.Namespace) -> None:
    print(f"数据目录: {d}")
    for name in ("notes.json", "config.json"):
        p = d / name
        if p.is_file():
            print(f"  {name}: 存在 ({p.stat().st_size} 字节)")
        else:
            print(f"  {name}: 不存在（{p}）")


def cmd_validate(d: Path, _args: argparse.Namespace) -> None:
    ok = True
    try:
        notes = load_json(notes_path(d), default_notes())
        errs = validate_notes(notes)
        if errs:
            ok = False
            print(f"{notes_path(d)} 有 {len(errs)} 处问题：")
            for e in errs:
                print("  -", e)
        else:
            print(f"notes.json 合法：{len(notes.get('events', []))} 条记事")
    except SystemExit as e:
        ok = False
        print(e)
    try:
        cfg = load_json(config_path(d), default_config())
        errs = validate_config(cfg)
        if errs:
            ok = False
            print(f"{config_path(d)} 有 {len(errs)} 处问题：")
            for e in errs:
                print("  -", e)
        else:
            print("config.json 合法")
    except SystemExit as e:
        ok = False
        print(e)
    if not ok:
        sys.exit(1)


def cmd_list(d: Path, args: argparse.Namespace) -> None:
    data = load_json(notes_path(d), default_notes())
    events = [e for e in data.get("events", []) if isinstance(e, dict)]
    if args.date:
        if not valid_date(args.date):
            raise SystemExit("--date 必须是 YYYY-MM-DD")
        events = [e for e in events if e.get("date") == args.date]
    if not events:
        print("（没有记事）")
        return
    for ev in events:
        cal = "农历" if ev.get("cal") == "lunar" else "公历"
        t = ev.get("time") or "全天"
        lunar = ""
        if ev.get("cal") == "lunar" and ev.get("lm") and ev.get("ld"):
            lunar = f" 农历{ev['lm']}月{ev['ld']}日"
        rep = repeat_desc(ev.get("repeat"))
        done = ""
        if ev.get("done"):
            done = f" 已完成{len(ev['done'])}次"
        print(
            f"{ev.get('id', '?'):16} [{TYPE_LABEL.get(ev.get('type'), ev.get('type'))}] "
            f"{ev.get('title', '')} | {cal} {ev.get('date', '?')}{lunar} | {t} | "
            f"提醒:{ev.get('remind', 'none')} | {rep}{done}"
        )
        if ev.get("note"):
            print(f"{'':16} 备注: {ev['note']}")


def cmd_add(d: Path, args: argparse.Namespace) -> None:
    data = load_json(notes_path(d), default_notes())
    data["v"] = 1
    data.setdefault("chime", default_notes()["chime"])
    data.setdefault("defaultTime", "09:00")
    events = data.setdefault("events", [])
    date = args.date or today_key()
    if not valid_date(date):
        raise SystemExit("--date 必须是 YYYY-MM-DD")
    ev: dict = {
        "id": new_id(events),
        "type": args.type,
        "title": args.title,
        "cal": args.cal,
        "date": date,
        "time": args.time or "",
        "remind": args.remind,
        "repeat": build_repeat(args),
        "note": args.note or "",
        "done": {},
    }
    if args.cal == "lunar":
        if args.lm is None or args.ld is None:
            raise SystemExit("农历事项需要同时提供 --lm（1..12）和 --ld（1..30）")
        ev["lm"] = args.lm
        ev["ld"] = args.ld
    events.append(ev)
    save_notes(d, data)
    print(f"已添加：{ev['id']}  {ev['title']}（{ev['date']}）")


def cmd_update(d: Path, args: argparse.Namespace) -> None:
    data = load_json(notes_path(d), default_notes())
    events = data.setdefault("events", [])
    ev = next((e for e in events if isinstance(e, dict) and e.get("id") == args.id), None)
    if ev is None:
        raise SystemExit(f"找不到记事 id={args.id}")
    if args.title is not None:
        ev["title"] = args.title
    if args.type is not None:
        ev["type"] = args.type
    if args.date is not None:
        if not valid_date(args.date):
            raise SystemExit("--date 必须是 YYYY-MM-DD")
        ev["date"] = args.date
    if args.time is not None:
        ev["time"] = args.time
    if args.remind is not None:
        ev["remind"] = args.remind
    if args.note is not None:
        ev["note"] = args.note
    if args.cal is not None:
        ev["cal"] = args.cal
    if args.lm is not None:
        ev["lm"] = args.lm
    if args.ld is not None:
        ev["ld"] = args.ld
    if ev.get("cal") == "lunar" and ("lm" not in ev or "ld" not in ev):
        raise SystemExit("农历事项需要同时有 lm 和 ld")
    if args.repeat is not None:
        ev["repeat"] = build_repeat(args)
    save_notes(d, data)
    print(f"已更新：{ev['id']}  {ev.get('title')}")


def cmd_delete(d: Path, args: argparse.Namespace) -> None:
    data = load_json(notes_path(d), default_notes())
    events = data.setdefault("events", [])
    rest = [e for e in events if not (isinstance(e, dict) and e.get("id") == args.id)]
    if len(rest) == len(events):
        raise SystemExit(f"找不到记事 id={args.id}")
    data["events"] = rest
    save_notes(d, data)
    print(f"已删除：{args.id}")


def cmd_done(d: Path, args: argparse.Namespace) -> None:
    data = load_json(notes_path(d), default_notes())
    events = data.setdefault("events", [])
    ev = next((e for e in events if isinstance(e, dict) and e.get("id") == args.id), None)
    if ev is None:
        raise SystemExit(f"找不到记事 id={args.id}")
    key = args.date or today_key()
    if not valid_date(key):
        raise SystemExit("--date 必须是 YYYY-MM-DD")
    done = ev.setdefault("done", {})
    if args.undo:
        done.pop(key, None)
        print(f"已取消完成：{ev.get('title')}（{key}）")
    else:
        done[key] = int(time.time() * 1000)
        print(f"已标记完成：{ev.get('title')}（{key}）")
    save_notes(d, data)


def parse_scalar(raw: str):
    """按 JSON 解析（true/false/null/数字/对象），失败则当字符串。"""
    try:
        return json.loads(raw)
    except json.JSONDecodeError:
        return raw


def cmd_config(d: Path, args: argparse.Namespace) -> None:
    if args.action == "show":
        cfg = load_json(config_path(d), default_config())
        print(json.dumps(cfg, ensure_ascii=False, indent=2))
        return
    preset = default_config()
    disk = load_json(config_path(d), {})
    cfg = {**preset, **disk}
    cfg["chime"] = {**preset["chime"], **(disk.get("chime") or {})}
    # 旧版把预设名写在 skin：迁到 accent_preset（仅当尚未设置时，避免覆盖新写入的预设颜色）
    if cfg.get("skin") not in ("default", "custom"):
        old_skin = str(cfg.get("skin") or "")
        if cfg.get("accent_preset") in (None, "") and old_skin in (
            "default", "vermilion", "celadon", "ink", "lavender", "amber", "sakura", "ocean", "sandalwood"
        ):
            cfg["accent_preset"] = old_skin
        cfg["skin"] = "default"
    touched: set[str] = set()
    for item in args.pairs:
        if "=" not in item:
            raise SystemExit(f"参数格式应为 key=value：{item}")
        key, raw = item.split("=", 1)
        key = key.strip()
        raw = raw.strip()
        if key == "city":
            touched.add("city")
            if raw in ("", "null", "None"):
                cfg["city"] = None
            elif raw.startswith("{"):
                cfg["city"] = parse_scalar(raw)
            elif raw in QUICK_CITIES:
                lat, lon = QUICK_CITIES[raw]
                cfg["city"] = {"name": raw, "lat": lat, "lon": lon, "geo": False}
            else:
                raise SystemExit(
                    f"未知城市 {raw}：可用内置城市 {', '.join(QUICK_CITIES)} 或 JSON 对象 "
                    + '{"name":"北京","lat":39.9,"lon":116.4}'
                )
        elif key.startswith("chime."):
            sub = key.split(".", 1)[1]
            if sub not in cfg["chime"]:
                raise SystemExit(f"未知配置项：{key}")
            cfg["chime"][sub] = parse_scalar(raw)
        elif key in ("mode", "auto_start", "tray_icon", "theme", "custom_base", "layout", "events_enabled", "default_time", "accent_preset", "skin", "skin_file", "skin_images", "skin_level", "skin_level_pct", "glass", "style_colors", "style_text_size", "style_bg_alpha", "style_card_alpha"):
            touched.add(key)
            cfg[key] = parse_scalar(raw)
        else:
            raise SystemExit(f"未知配置项：{key}（可用：mode city auto_start tray_icon theme custom_base layout events_enabled default_time accent_preset skin skin_file skin_images skin_level skin_level_pct glass style_colors style_text_size style_bg_alpha style_card_alpha chime.*）")
    # style_colors 必须是对象（写 null 会回退为空对象 = 全部跟随主题）
    if cfg.get("style_colors") is None:
        cfg["style_colors"] = {}
    style_keys = {"style_colors", "style_text_size", "style_bg_alpha", "style_card_alpha"}
    if "theme" in touched:
        # 显式指定主题：若切到 custom 且未给 custom_base，沿用此前明暗基准
        if cfg.get("theme") == "custom" and not cfg.get("custom_base"):
            cfg["custom_base"] = "system"
    elif touched & style_keys and cfg.get("theme") != "custom":
        # 只改文字色 / 字号 / 透明度：与界面操作一致，自动进入自定义外观模式并沿用当前明暗基准
        base = cfg.get("theme")
        if base not in ("light", "dark"):
            base = "system"
        cfg["theme"] = "custom"
        cfg["custom_base"] = base
    save_config(d, cfg)
    print("已更新 config.json：")
    print(json.dumps(cfg, ensure_ascii=False, indent=2))


RELOAD_MSG_NAME = "ZhishiCalendarReload"
MAIN_WINDOW_TITLE = "知时日历"


def notify_calendar() -> bool:
    """通过系统广播消息 ZhishiCalendarReload 通知运行中的日历立即重载配置与记事。

    使用 HWND_BROADCAST 广播：即使同时运行多个实例（如安装版 + 便携版）也都能收到，
    不依赖后台监听线程或命名事件句柄。返回发送时是否存在运行中的日历主窗口；
    未在运行时文件已落盘，下次启动自然读取。
    """
    if sys.platform != "win32":
        return False
    import ctypes

    u32 = ctypes.windll.user32
    u32.RegisterWindowMessageW.argtypes = [ctypes.c_wchar_p]
    u32.RegisterWindowMessageW.restype = ctypes.c_uint
    u32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
    u32.PostMessageW.restype = ctypes.c_int
    u32.FindWindowW.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p]
    u32.FindWindowW.restype = ctypes.c_void_p

    hwnd = u32.FindWindowW(None, MAIN_WINDOW_TITLE)
    msg = u32.RegisterWindowMessageW(RELOAD_MSG_NAME)
    if msg:
        u32.PostMessageW(ctypes.c_void_p(0xFFFF), msg, 0, 0)  # HWND_BROADCAST
    return bool(hwnd)


def report_notify() -> None:
    if notify_calendar():
        print("已通知运行中的日历立即重新加载。")
    else:
        print("日历当前未在运行，数据已保存，下次启动时自动读取。")


def main() -> None:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")

    ap = argparse.ArgumentParser(description="知时日历 notes.json / config.json 读写工具")
    ap.add_argument("--data-dir", default=None, help="数据目录（默认自动定位）")
    ap.add_argument("--no-notify", action="store_true", help="写入后不主动通知运行中的日历进程重载")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("path", help="显示数据目录与文件状态")
    sub.add_parser("validate", help="校验 notes.json / config.json")
    sub.add_parser("notify", help="通知正在运行的日历进程立即重读磁盘上的配置与记事")

    p_list = sub.add_parser("list", help="列出记事")
    p_list.add_argument("--date", default=None, help="只看锚点日期等于该天（YYYY-MM-DD）的记事")
    p_list.add_argument("--all", action="store_true", help="（默认即全部，保留兼容）")

    def add_common(p: argparse.ArgumentParser) -> None:
        p.add_argument("--type", choices=TYPES, default=None, help="todo/remind/anniv/memo")
        p.add_argument("--title", default=None)
        p.add_argument("--date", default=None, help="YYYY-MM-DD（锚点日期）")
        p.add_argument("--time", default=None, help='HH:MM，空字符串=全天')
        p.add_argument("--remind", choices=REMINDS, default=None)
        p.add_argument("--note", default=None)
        p.add_argument("--cal", choices=CALS, default=None)
        p.add_argument("--lm", type=int, default=None, help="农历月 1..12")
        p.add_argument("--ld", type=int, default=None, help="农历日 1..30")
        p.add_argument("--repeat", choices=REPEATS, default=None)
        p.add_argument("--n", type=int, default=None, help="everyN 的间隔天数")
        p.add_argument("--weekdays", default=None, help="weekly 的星期，如 1,3,5（0=周日）")
        p.add_argument("--day", type=int, default=None, help="monthly 的公历日 1..31")
        p.add_argument("--minute", type=int, default=None, help="hourly 的分钟 0..59")
        p.add_argument("--from", dest="from_hour", type=int, default=None, help="hourly 起始小时")
        p.add_argument("--to", dest="to_hour", type=int, default=None, help="hourly 结束小时")

    p_add = sub.add_parser("add", help="新增记事")
    add_common(p_add)
    p_add.set_defaults(type="todo", remind="none", cal="solar")

    p_upd = sub.add_parser("update", help="修改记事（只改给出的字段）")
    p_upd.add_argument("id")
    add_common(p_upd)

    p_del = sub.add_parser("delete", help="删除记事")
    p_del.add_argument("id")

    p_done = sub.add_parser("done", help="标记 / 取消完成待办")
    p_done.add_argument("id")
    p_done.add_argument("--date", default=None, help="发生日期 YYYY-MM-DD（默认今天）")
    p_done.add_argument("--undo", action="store_true", help="取消完成")

    p_cfg = sub.add_parser("config", help="查看 / 修改 config.json")
    p_cfg.add_argument("action", choices=("show", "set"))
    p_cfg.add_argument("pairs", nargs="*", help="key=value ...（action=set 时）")

    args = ap.parse_args()
    d = resolve_data_dir(args.data_dir)

    if args.cmd == "path":
        cmd_path(d, args)
        return
    if args.cmd == "validate":
        cmd_validate(d, args)
        return
    if args.cmd == "notify":
        report_notify()
        return
    if args.cmd == "list":
        cmd_list(d, args)
        return

    # 以下子命令会修改文件
    if args.cmd == "add":
        if not args.title:
            raise SystemExit("add 需要 --title")
        cmd_add(d, args)
    elif args.cmd == "update":
        cmd_update(d, args)
    elif args.cmd == "delete":
        cmd_delete(d, args)
    elif args.cmd == "done":
        cmd_done(d, args)
    elif args.cmd == "config":
        cmd_config(d, args)
        if args.action != "set":
            return
    else:
        return

    # add / update / delete / done / config set 写入成功后默认主动通知日历立即重载
    if not args.no_notify:
        report_notify()


if __name__ == "__main__":
    main()
