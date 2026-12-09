"""Checks of the frame_source README (vision_preprocess#1, R6).

Usage: python3 -I readme_check.py <module dir> <root README.md>
Prints one "ok: <check>" / "FAIL: <check>: <why>" line per check; exit 1
if any check failed, 0 otherwise.

What the module README (<module dir>/README.md) must hold:
  - headings (any level) for 用途, 輸入輸出, 參數與預設值, 使用方式
    (輸入與輸出 / 參數和預設值 are accepted too)
  - every port of module.toml on one line together with its type (a table
    row such as "| `color` | `sensor_msgs/msg/Image` | ... |")
  - every parameter of config/frame_source.param.yaml (dotted names under
    "/**" ros__parameters), read from the file at test time:
      * documented keys (tolerance_ns, buffer_size, scheduler.*): the full
        dotted name on a line that also shows its default value from the
        param file (bool as true / false)
      * the other keys (topics.*, qos.*): the full dotted name, or a
        pattern in backticks that matches it, in which `*` or `<name>`
        stands for one segment and `{a,b}` for one of the listed words,
        e.g. `topics.<dir>.<port>` or `qos.{input,output}.*.depth`
  - no home directory path (/home/..., /Users/..., /root/..., $HOME, or a
    ~/ path other than a ROS private name ~/input/..., ~/output/...)
What the root README must hold:
  - the module name frame_source with a link to modules/frame_source/README.md
  - no longer the placeholder text 佔位中 / 尚未實作
"""

import os
import re
import sys

import tomli
import yaml

# Keys whose default value must appear next to them.
DOCUMENTED = re.compile(r"^(tolerance_ns|buffer_size|scheduler\..+)$")
HEADINGS = {
    "用途": r"用途",
    "輸入輸出": r"輸入(與|和|及)?輸出",
    "參數與預設值": r"參數(與|和|及)?預設值",
    "使用方式": r"使用方式",
}
HOME_PATH = re.compile(r"/home/|/Users/|/root/|\$HOME|\$\{HOME\}|~/(?!input/|output/|<)")
# A name / value standing alone: not part of a longer dotted name or path.
EDGE_L, EDGE_R = r"(?<![\w./-])", r"(?![\w/-]|\.\w)"

fails = 0


def ok(name):
    print(f"ok:   {name}")


def fail(name, why):
    global fails
    fails += 1
    print(f"FAIL: {name}: {why}")


def leaves(d, pre=""):
    for k, v in d.items():
        if isinstance(v, dict):
            yield from leaves(v, f"{pre}{k}.")
        else:
            yield f"{pre}{k}", v


def show(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    return str(v)


def standalone(word):
    return re.compile(EDGE_L + re.escape(word) + EDGE_R)


def pattern_regex(token):
    """Regex of a backticked pattern like qos.<dir>.<port>.{depth,history}."""
    out = ""
    for part in re.split(r"(\*|<[^>]*>|\{[^}]*\})", token):
        if part == "*" or (part.startswith("<") and part.endswith(">")):
            out += r"[^.]+"
        elif part.startswith("{") and part.endswith("}"):
            out += "(" + "|".join(re.escape(w.strip()) for w in part[1:-1].split(",")) + ")"
        else:
            out += re.escape(part)
    return re.compile(out + r"\Z")


def check_module_readme(mod, text):
    lines = text.splitlines()

    for name, rx in HEADINGS.items():
        if any(re.match(r"^#{1,6}\s.*" + rx, l) for l in lines):
            ok(f"heading {name}")
        else:
            fail(f"heading {name}", "no markdown heading containing it")

    spec = tomli.load(open(os.path.join(mod, "module.toml"), "rb"))
    for direction in ("inputs", "outputs"):
        for p in spec.get(direction, []):
            port, typ = p["port"], p["type"]
            name = f"{direction[:-1]} port {port} with type {typ}"
            if any(standalone(port).search(l) and typ in l for l in lines):
                ok(name)
            else:
                fail(name, "no line names the port together with its type")

    params = yaml.safe_load(open(os.path.join(mod, "config", "frame_source.param.yaml")))
    params = params["/**"]["ros__parameters"]
    patterns = [pattern_regex(t) for t in re.findall(r"`([^`\s]+)`", text)
                if re.search(r"[*<{]", t)]
    for key, value in leaves(params):
        key_rx = standalone(key)
        if DOCUMENTED.match(key):
            want = show(value)
            name = f"parameter {key} with its default {want}"
            rows = [l for l in lines if key_rx.search(l)]
            if not rows:
                fail(name, "not in the README")
            elif not any(standalone(want).search(key_rx.sub("", l)) for l in rows):
                fail(name, f"no line with {key} shows {want}: {rows}")
            else:
                ok(name)
        else:
            name = f"parameter {key} (by name or pattern)"
            if key_rx.search(text) or any(p.match(key) for p in patterns):
                ok(name)
            else:
                fail(name, "neither the name nor a backticked pattern matching it")

    bad = [f"{i}: {l.strip()}" for i, l in enumerate(lines, 1) if HOME_PATH.search(l)]
    if bad:
        fail("no home directory path", "; ".join(bad))
    else:
        ok("no home directory path")


def check_root_readme(path):
    try:
        text = open(path, encoding="utf-8").read()
    except OSError as e:
        fail("root README readable", str(e))
        return
    link = re.compile(r"\]\((\./)?modules/frame_source/README\.md(#[^)]*)?\)")
    if "frame_source" in text and link.search(text):
        ok("root README lists frame_source, linked to modules/frame_source/README.md")
    else:
        fail("root README lists frame_source, linked to modules/frame_source/README.md",
             "no frame_source / no markdown link to modules/frame_source/README.md")
    stale = [w for w in ("佔位中", "尚未實作") if w in text]
    if stale:
        fail("root README no longer a placeholder", f"still has {stale}")
    else:
        ok("root README no longer a placeholder")


def main():
    mod, root_readme = sys.argv[1], sys.argv[2]
    readme = os.path.join(mod, "README.md")
    if os.path.isfile(readme):
        ok("modules/frame_source/README.md exists")
        check_module_readme(mod, open(readme, encoding="utf-8").read())
    else:
        fail("modules/frame_source/README.md exists", f"no {readme}")
    check_root_readme(root_readme)
    print(f"readme_check: {fails} check(s) failed" if fails else "readme_check: all checks passed")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
