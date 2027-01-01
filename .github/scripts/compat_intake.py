#!/usr/bin/env python3
"""compat intake helper.

Reads a compat issue form, validates it, and turns it into a single-entry
insertion into compat/qq.json. The manifest is edited at text level so the
array keeps one element per line and a PR only ever adds or rewrites one line.

Subcommands:
    plan      parse the issue body, decide what to do, write plan.json
    apply     carry out plan.json against compat/qq.json
    validate  check compat/qq.json against compat/qq.schema.json
    verify    fail when compat/qq.json holds duplicate (platform, build) keys
"""

import json
import os
import re
import sys
import unicodedata
from pathlib import Path

MANIFEST = Path("compat/qq.json")
SCHEMA = Path("compat/qq.schema.json")
PLAN = Path("plan.json")

CONFIRM = "以上信息准确"
PLATFORMS = {"linux": "linux", "windows": "windows"}
VERDICTS = {"可正常注入": "good", "会导致注入失败": "bad"}
TARGET = {"good": "knownGoodVersions", "bad": "knownBadVersions"}

FULL_FORM = re.compile(r"^(\d+\.\d+\.\d+)-(\d+)$")
BUILD_FORM = re.compile(r"^(\d+)$")


#  issue body


def sections(body):
    """Split an issue form body into {heading: text}."""
    out = {}
    key = None
    for line in body.splitlines():
        if line.startswith("### "):
            key = line[4:].strip()
            out[key] = []
        elif key is not None:
            out[key].append(line)
    return {k: "\n".join(v).strip() for k, v in out.items()}


def field(sec, name):
    value = sec.get(name, "")
    if value.strip() in ("", "_No response_"):
        return ""
    return value.strip()


def normalize_version(raw):
    text = unicodedata.normalize("NFKC", raw)
    text = re.sub(r"```[A-Za-z0-9_-]*", "", text)
    text = text.replace("`", "")
    text = re.sub(r"\s+", "", text)
    if text[:1] in ("v", "V"):
        text = text[1:]
    return text


def parse_version(raw):
    """Return (version, build) where version may be None."""
    text = normalize_version(raw)
    match = FULL_FORM.match(text)
    if match:
        return match.group(1), match.group(2)
    match = BUILD_FORM.match(text)
    if match:
        return None, match.group(1)
    return None, None


def checked(sec):
    body = sec.get("确认", "")
    pattern = r"^-\s*\[[xX]\]\s*" + re.escape(CONFIRM)
    return re.search(pattern, body, re.MULTILINE) is not None


#  manifest


def load_manifest():
    return json.loads(MANIFEST.read_text(encoding="utf-8"))


def entries(manifest, key):
    value = manifest.get(key)
    return value if isinstance(value, list) else []


def same_key(entry, platform, build):
    """A missing platform on an entry means it applies to every platform."""
    entry_platform = entry.get("platform") or ""
    if entry_platform and entry_platform != platform:
        return False
    return str(entry.get("build") or "") == build


def locate(manifest, key, platform, build):
    for index, entry in enumerate(entries(manifest, key)):
        if same_key(entry, platform, build):
            return index, entry
    return None, None


def sort_key(entry):
    platform = entry.get("platform") or ""
    try:
        build = int(entry.get("build"))
    except (TypeError, ValueError):
        build = -1
    return (platform, build)


def read_array(lines, key):
    """Locate `"key": [` and return (start, end, item_indent, items)."""
    start = None
    for index, line in enumerate(lines):
        if re.match(rf'^\s*"{re.escape(key)}"\s*:\s*\[\s*$', line):
            start = index
            break
    if start is None:
        raise SystemExit(f"compat: 找不到数组 {key}")
    indent = len(lines[start]) - len(lines[start].lstrip())
    end = None
    for index in range(start + 1, len(lines)):
        if lines[index].strip().rstrip(",") == "]":
            end = index
            break
    if end is None:
        raise SystemExit(f"compat: 数组 {key} 没有闭合")
    items = []
    for line in lines[start + 1 : end]:
        text = line.strip()
        if text:
            items.append(text.rstrip(","))
    return start, end, " " * (indent + 2), items


def write_array(lines, start, end, item_indent, items):
    block = [f"{item_indent}{item}," for item in items]
    if block:
        block[-1] = block[-1].rstrip(",")
    return lines[: start + 1] + block + lines[end:]


def dump(entry):
    return json.dumps(entry, ensure_ascii=False, separators=(",", ":"))


#  plan


def fail(comment, label=""):
    return {"ok": False, "action": "reject", "comment": comment, "label": label}


def plan():
    body = os.environ.get("ISSUE_BODY", "")
    sec = sections(body)

    if not checked(sec):
        return fail(
            "勾选正文最后的确认框后，我会重新校验并生成 PR。",
            "",
        )

    platform_raw = field(sec, "平台").lower()
    platform = PLATFORMS.get(platform_raw)
    if platform is None:
        return fail("平台只能是 Linux 或 Windows。", "compat:invalid")

    verdict_raw = field(sec, "结论")
    verdict = VERDICTS.get(verdict_raw)
    if verdict is None:
        return fail("结论只能是「可正常注入」或「会导致注入失败」。", "compat:invalid")

    version, build = parse_version(field(sec, "版本"))
    if build is None:
        return fail(
            "版本格式不对，只接受 `3.2.36-54395` 或 `54395` 两种写法。",
            "compat:invalid",
        )

    evidence = field(sec, "依据")
    if not evidence:
        return fail("依据不能为空，写一下是怎么验证的。", "compat:invalid")

    reason = " ".join(evidence.split())
    if len(reason) > 300:
        reason = reason[:297] + "..."

    manifest = load_manifest()
    target = TARGET[verdict]
    other = TARGET["bad" if verdict == "good" else "good"]

    index, existing = locate(manifest, target, platform, build)
    if existing is not None:
        if version and existing.get("version") and existing["version"] != version:
            return fail(
                "构建号 {} 在 {} 里已经登记为版本 {}，和这次的 {} 冲突，需要人工判断。".format(build, target, existing["version"], version),
                "compat:conflict",
            )
        if version and not existing.get("version"):
            return {
                "ok": True,
                "action": "annotate",
                "platform": platform,
                "build": build,
                "version": version,
                "verdict": verdict,
                "target": target,
                "index": index,
                "reason": reason,
                "comment": "",
                "label": "",
            }
        return fail(
            f"构建号 {build} 已经在 {target} 里登记过了，不需要重复提交。",
            "",
        )

    _, opposite = locate(manifest, other, platform, build)
    if opposite is not None:
        return fail(
            f"构建号 {build} 已经在 {other} 里登记，和这次的结论相反，需要人工判断。",
            "compat:conflict",
        )

    return {
        "ok": True,
        "action": "add",
        "platform": platform,
        "build": build,
        "version": version,
        "verdict": verdict,
        "target": target,
        "index": None,
        "reason": reason,
        "comment": "",
        "label": "",
    }


def decorate(result):
    """Add the commit message, PR title and PR body for an accepted report."""
    if not result.get("ok"):
        return result
    number = os.environ.get("ISSUE_NUMBER", "")
    platform = result["platform"]
    build = result["build"]
    version = result.get("version")
    target = result["target"]
    shown = f"{version}-{build}" if version else build

    if result["action"] == "annotate":
        message = f"compat: annotate {platform} {build} with version {version} [skip ci]"
        summary = "补上版本号"
    else:
        message = f"compat: add {platform} {shown} to {target} [skip ci]"
        summary = "新增条目"

    result["message"] = message
    result["title"] = message.replace(" [skip ci]", "")
    result["pr_body"] = "\n".join(
        [
            f"自动生成自 #{number}。",
            "",
            "| 平台 | 版本 | 构建 | 目标 | 动作 |",
            "| --- | --- | --- | --- | --- |",
            "| {} | {} | {} | `{}` | {} |".format(platform, version or "—", build, target, summary),
            "",
            "依据：{}".format(result["reason"]),
            "",
            f"Closes #{number}",
        ]
    )
    return result


def emit_plan(result):
    PLAN.write_text(
        json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    path = os.environ.get("GITHUB_OUTPUT")
    if not path:
        return
    with open(path, "a", encoding="utf-8") as handle:
        for key in ("ok", "action", "label"):
            value = result.get(key, "")
            if isinstance(value, bool):
                value = "true" if value else "false"
            handle.write(f"{key}={value}\n")


#  apply


def build_entry(result):
    entry = {"platform": result["platform"]}
    if result.get("version"):
        entry["version"] = result["version"]
    entry["build"] = result["build"]
    if result["verdict"] == "bad":
        entry["reason"] = result["reason"]
    else:
        entry["note"] = result["reason"]
    return entry


def apply():
    result = json.loads(PLAN.read_text(encoding="utf-8"))
    if not result.get("ok"):
        raise SystemExit("compat: plan 未通过，不能写入")

    lines = MANIFEST.read_text(encoding="utf-8").split("\n")
    start, end, item_indent, items = read_array(lines, result["target"])
    parsed = [json.loads(item) for item in items]

    if result["action"] == "annotate":
        entry = parsed[result["index"]]
        entry["version"] = result["version"]
        order = (
            "platform",
            "version",
            "build",
            "reason",
            "note",
            "fixedInDesktopVersion",
        )
        parsed[result["index"]] = {k: entry[k] for k in order if k in entry}
    else:
        entry = build_entry(result)
        position = len(parsed)
        for index, item in enumerate(parsed):
            if sort_key(item) > sort_key(entry):
                position = index
                break
        parsed.insert(position, entry)

    lines = write_array(lines, start, end, item_indent, [dump(item) for item in parsed])
    MANIFEST.write_text("\n".join(lines), encoding="utf-8")


#  checks


def validate():
    try:
        import jsonschema
    except ImportError:
        raise SystemExit("compat: 需要 jsonschema，先 pip install jsonschema")
    manifest = load_manifest()
    schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
    jsonschema.validate(manifest, schema)


def verify():
    manifest = load_manifest()
    bad = False
    for key in ("knownGoodVersions", "knownBadVersions"):
        seen = {}
        for entry in entries(manifest, key):
            pair = (entry.get("platform") or "", str(entry.get("build") or ""))
            if pair in seen:
                print("compat: {} 里 {}/{} 重复".format(key, pair[0] or "*", pair[1]))
                bad = True
            seen[pair] = True
    if bad:
        raise SystemExit(1)


def main(argv):
    if len(argv) != 2:
        raise SystemExit("usage: compat_intake.py {plan|apply|validate|verify}")
    command = argv[1]
    if command == "plan":
        emit_plan(decorate(plan()))
    elif command == "apply":
        apply()
    elif command == "validate":
        validate()
    elif command == "verify":
        verify()
    else:
        raise SystemExit(f"unknown command: {command}")


if __name__ == "__main__":
    main(sys.argv)
