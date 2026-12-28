#!/usr/bin/env python3
"""发布门禁：未通过 Code Review 签核与 E2E 测试的版本，不允许上线。

设计要点：
1. `code_digest`：对参与构建、打包、运行与发布的源码/脚本/安装器/工作流文件做聚合 SHA-256，
   **排除** `docs/release-gates/`（门禁文件自身）、`target/`、`dist/` 等构建产物。
   因此「先提交代码并在该代码上完成 Review + E2E 签核 → 再单独提交门禁 JSON 并打 tag」时，
   tag 对应的 `code_digest` 与签核时完全一致，不产生自引用循环；而签核后只要改动任何一行代码，
   `code_digest` 立即不匹配，门禁拦截上线。
2. 本地完成 Code Review 与 E2E 后执行 `sign` 生成 `docs/release-gates/<tag>.json`；
3. CI（`release.yml`）在打 tag 发布流程中**强制执行**：
   - 发布前 `verify` 校验门禁签核文件与 `code_digest`；
   - 强制重新运行完整 E2E（`tools/e2e_test.py`），任何场景失败 job 立即失败；
   - 打包后用 `--ci-e2e-report` 做最终 `verify`，全部通过才执行 `softprops/action-gh-release`。

用法：
    python tools/release_gate.py digest
    python tools/release_gate.py sign --tag v1.1.9 --report dist/e2e-report.json \
        --reviewer "AI Agent" --review-summary "..." --findings-json path.json
    python tools/release_gate.py verify --tag v1.1.9 [--ci-e2e-report dist/e2e-report-ci.json]
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GATES_DIR = ROOT / "docs" / "release-gates"
MIN_E2E_CASES = 16

# 参与 code_digest 的目录与文件（相对仓库根目录）
DIGEST_DIRS = [
    "zhishi-calendar",
    "zhishi-clock",
    "zhishi-events",
    "skills",
    "installer",
    "tools",
    ".github/workflows",
]
DIGEST_FILES = [
    "README.md",
    "README.en.md",
    "CHANGELOG.md",
]
SKIP_PARTS = {"target", "dist", "__pycache__", ".tmp", "node_modules"}
SKIP_SUFFIXES = {".pyc", ".pyo", ".bmp", ".png", ".log"}


def iter_digest_files() -> list[Path]:
    files: set[Path] = set()
    for d in DIGEST_DIRS:
        base = ROOT / d
        if not base.exists():
            continue
        for p in base.rglob("*"):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(ROOT).parts
            if any(part in SKIP_PARTS for part in rel_parts):
                continue
            if p.suffix.lower() in SKIP_SUFFIXES:
                continue
            if p.name in ("Cargo.lock", "Cargo.toml") or p.suffix.lower() in (".rs", ".py", ".yml", ".yaml", ".toml", ".js", ".iss", ".txt", ".ico", ".rc", ".h", ".c"):
                files.add(p)
    for f in DIGEST_FILES:
        p = ROOT / f
        if p.is_file():
            files.add(p)
    return sorted(files, key=lambda p: p.relative_to(ROOT).as_posix())


def compute_code_digest() -> tuple[str, int]:
    h = hashlib.sha256()
    files = iter_digest_files()
    for p in files:
        rel = p.relative_to(ROOT).as_posix()
        # 归一化行尾为 LF 后哈希，避免 Windows CRLF 与 Linux/CI LF checkout 差异造成误报
        raw = p.read_bytes().replace(b"\r\n", b"\n")
        h.update(rel.encode("utf-8"))
        h.update(b"\x00")
        h.update(hashlib.sha256(raw).digest())
        h.update(b"\x00")
    return h.hexdigest(), len(files)


def main_version() -> str:
    txt = (ROOT / "zhishi-calendar" / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', txt)
    if not m:
        raise SystemExit("无法读取 zhishi-calendar/Cargo.toml version")
    return m.group(1)


def gate_path(tag: str) -> Path:
    return GATES_DIR / f"{tag}.json"


def verify(tag: str, ci_e2e_report: Path | None = None) -> list[str]:
    errors: list[str] = []
    version = tag.lstrip("v")

    gp = gate_path(tag)
    if not gp.is_file():
        errors.append(f"缺少发布门禁签核文件：{gp.relative_to(ROOT)}（未完成 Code Review / E2E 或未执行 release_gate.py sign，禁止上线）")
    else:
        try:
            data = json.loads(gp.read_text(encoding="utf-8"))
        except Exception as e:
            errors.append(f"门禁文件 JSON 解析失败：{e}")
            data = {}

        if data:
            if data.get("schema_version") != 1:
                errors.append("门禁文件 schema_version 不为 1")
            if data.get("tag") != tag:
                errors.append(f"门禁文件 tag={data.get('tag')} 与当前 tag={tag} 不一致")
            if data.get("version") != version:
                errors.append(f"门禁文件 version={data.get('version')} 与 tag 版本 {version} 不一致")

            cur_digest, cnt = compute_code_digest()
            if data.get("code_digest") != cur_digest:
                errors.append(
                    f"code_digest 不匹配：签核时记录 {str(data.get('code_digest'))[:16]}…，当前代码树 {cur_digest[:16]}…"
                    "（签核后源码/脚本/文档有改动，必须重新 Code Review 并重跑 E2E 后重新签核）"
                )

            rv = data.get("review") or {}
            if rv.get("status") != "passed":
                errors.append("Code Review 状态不是 passed")
            if not (rv.get("reviewer") and str(rv.get("reviewer")).strip()):
                errors.append("Code Review 缺少 reviewer")
            if not (rv.get("summary") and str(rv.get("summary")).strip()):
                errors.append("Code Review 缺少 review summary")

            ev = data.get("e2e") or {}
            if ev.get("status") != "passed" or ev.get("failed") != 0:
                errors.append(f"E2E 状态非全过：status={ev.get('status')} failed={ev.get('failed')}")
            if int(ev.get("passed") or 0) < MIN_E2E_CASES:
                errors.append(f"E2E 通过用例数 {ev.get('passed')} 少于最低要求 {MIN_E2E_CASES}")

    mver = main_version()
    if mver != version:
        errors.append(f"zhishi-calendar/Cargo.toml version={mver} 与 tag 版本 {version} 不一致（请同步版本号后再发版）")

    ch = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8").replace("\r\n", "\n")
    m_ch = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## \[|\Z)", ch, re.S | re.M)
    if not m_ch or len(m_ch.group(1).strip()) < 30:
        errors.append(f"CHANGELOG.md 缺少 [{version}] 的实质更新内容小节")

    # 发布说明必须能正常生成且包含变更正文
    sys.path.insert(0, str(ROOT / "tools"))
    try:
        import release_notes

        body = release_notes.build(tag)
        if len(body) < 500 or "界面预览" not in body:
            errors.append("release_notes.py 生成的发布说明内容异常（过短或缺少预览段落）")
    except Exception as e:
        errors.append(f"release_notes.py 生成失败：{e}")

    if ci_e2e_report is not None:
        if not ci_e2e_report.is_file():
            errors.append(f"CI 刚执行的 E2E 报告不存在：{ci_e2e_report}")
        else:
            try:
                rep = json.loads(ci_e2e_report.read_text(encoding="utf-8"))
                if rep.get("status") != "passed" or rep.get("failed") != 0 or rep.get("passed", 0) < MIN_E2E_CASES:
                    errors.append(f"CI E2E 报告未全部通过：status={rep.get('status')} passed={rep.get('passed')} failed={rep.get('failed')}")
                if rep.get("version") != version:
                    errors.append(f"CI E2E 运行版本 {rep.get('version')} 与 tag 版本 {version} 不一致")
            except Exception as e:
                errors.append(f"CI E2E 报告解析失败：{e}")

    digest, cnt = compute_code_digest()
    if errors:
        print(f"[GATE] ✗ 发布门禁未通过（tag={tag}，code_digest={digest[:16]}…，文件数={cnt}）:")
        for e in errors:
            print(f"  - {e}")
        sys.exit(1)

    print(f"[GATE] ✓ 发布门禁全部通过：tag={tag} version={version} code_digest={digest[:16]}… 文件数={cnt}，允许进入打包与发布。")
    return errors


def cmd_sign(args: argparse.Namespace) -> None:
    tag = args.tag
    if not tag.startswith("v"):
        tag = "v" + tag
    version = tag.lstrip("v")
    rep_path = Path(args.report)
    if not rep_path.is_file():
        raise SystemExit(f"E2E 报告不存在：{rep_path}")
    rep = json.loads(rep_path.read_text(encoding="utf-8"))
    if rep.get("status") != "passed" or rep.get("failed") != 0 or rep.get("skipped", 0) > 0:
        raise SystemExit(f"E2E 报告未达到全绿（要求 failed=0 且 skipped=0）：status={rep.get('status')} failed={rep.get('failed')} skipped={rep.get('skipped')}")
    if int(rep.get("passed") or 0) < MIN_E2E_CASES:
        raise SystemExit(f"E2E 通过用例数不足：{rep.get('passed')} < {MIN_E2E_CASES}")
    if rep.get("version") != version:
        raise SystemExit(f"E2E 报告版本 {rep.get('version')} 与待发布 tag {tag} 不一致")
    if mver := main_version():
        if mver != version:
            raise SystemExit(f"Cargo.toml 版本 {mver} 与 tag 版本 {version} 不一致")

    findings: list[str] = []
    if args.findings_json:
        findings = json.loads(Path(args.findings_json).read_text(encoding="utf-8"))

    digest, cnt = compute_code_digest()
    doc = {
        "schema_version": 1,
        "tag": tag,
        "version": version,
        "created_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "code_digest": digest,
        "digest_file_count": cnt,
        "review": {
            "status": "passed",
            "reviewer": args.reviewer,
            "summary": args.review_summary,
            "findings_fixed": findings,
            "reviewed_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        },
        "e2e": {
            "status": rep["status"],
            "passed": rep["passed"],
            "failed": rep["failed"],
            "skipped": rep.get("skipped", 0),
            "duration_sec": rep.get("duration_sec"),
            "input_mode": rep.get("input_mode"),
            "report_sha256": hashlib.sha256(rep_path.read_bytes()).hexdigest(),
            "finished_at": rep.get("finished_at"),
            "cases": [c["name"] for c in rep.get("cases", []) if c.get("status") == "passed"],
        },
    }
    out = gate_path(tag)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"[GATE] 已写入门禁签核文件 {out.relative_to(ROOT)}（code_digest={digest[:16]}…，文件数={cnt}，E2E {rep['passed']} 项全过）。")
    print("[GATE] 请提交该文件（及所有源码改动）后再打 tag 推送，CI 会重新验证。")


def main() -> None:
    ap = argparse.ArgumentParser(description="知时日历 Code Review + E2E 发布门禁")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("digest", help="输出当前代码树 code_digest")

    p_sign = sub.add_parser("sign", help="在本地 Code Review 与 E2E 通过后生成门禁签核文件")
    p_sign.add_argument("--tag", required=True)
    p_sign.add_argument("--report", required=True, help="e2e_test.py 输出的 JSON 报告路径")
    p_sign.add_argument("--reviewer", default="AI Agent (Code Review)")
    p_sign.add_argument("--review-summary", required=True)
    p_sign.add_argument("--findings-json", default=None, help="已修复 review 问题清单 JSON 数组文件")

    p_ver = sub.add_parser("verify", help="CI/发布前校验门禁是否完备且代码未在签核后被改动")
    p_ver.add_argument("--tag", required=True)
    p_ver.add_argument("--ci-e2e-report", default=None, help="可选：CI 本次重新运行的 E2E JSON 报告，一并校验")

    args = ap.parse_args()
    if args.cmd == "digest":
        d, cnt = compute_code_digest()
        print(f"{d}  ({cnt} files)")
    elif args.cmd == "sign":
        cmd_sign(args)
    elif args.cmd == "verify":
        verify(args.tag, Path(args.ci_e2e_report).resolve() if args.ci_e2e_report else None)


if __name__ == "__main__":
    main()
