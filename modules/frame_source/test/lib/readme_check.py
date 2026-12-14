import os
import re
import sys

import tomli
import yaml

DOCUMENTED = re.compile(r"^(tolerance_ns|buffer_size|max_age_ns|scheduler\..+|inputs\..+)$")
HEADINGS = {
    "用途": r"用途",
    "輸入輸出": r"輸入(與|和|及)?輸出",
    "參數與預設值": r"參數(與|和|及)?預設值",
    "使用方式": r"使用方式",
}
HOME_PATH = re.compile(r"/home/|/Users/|/root/|\$HOME|\$\{HOME\}|~/(?!input/|output/|<)")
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
    out = ""
    for part in re.split(r"(\*|<[^>]*>|\{[^}]*\})", token):
        if part == "*" or (part.startswith("<") and part.endswith(">")):
            out += r"[^.]+"
        elif part.startswith("{") and part.endswith("}"):
            out += "(" + "|".join(re.escape(w.strip()) for w in part[1:-1].split(",")) + ")"
        else:
            out += re.escape(part)
    return re.compile(out + r"\Z")


def yaml_blocks(text):
    for body in re.findall(r"^```ya?ml[^\n]*\n(.*?)^```", text, re.S | re.M):
        try:
            yield yaml.safe_load(body)
        except yaml.YAMLError:
            continue


def color_only(doc):
    try:
        inputs = doc["/**"]["ros__parameters"]["inputs"]
        return (inputs["depth"]["enabled"] is False
                and inputs["camera_info"]["enabled"] is False)
    except (KeyError, TypeError):
        return False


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

    name = "CONTINUOUS backstep beyond tolerance_ns is published with a warn log"
    if any("倒退" in l and "tolerance_ns" in l and "warn" in l for l in lines):
        ok(name)
    else:
        fail(name, "no line mentions 倒退 together with tolerance_ns and warn")

    name = "disabled depth / camera_info are published as empty messages"
    if any("關閉" in l and "空訊息" in l for l in lines):
        ok(name)
    else:
        fail(name, "no line mentions 關閉 together with 空訊息")

    name = "color-only example param file (inputs.depth/camera_info.enabled false)"
    if any(color_only(d) for d in yaml_blocks(text)):
        ok(name)
    else:
        fail(name, "no ```yaml block with /**.ros__parameters.inputs."
                   "{depth,camera_info}.enabled: false")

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
