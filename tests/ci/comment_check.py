import os
import re
import sys

SKIP_DIRS = {".base", ".git", "target"}
SHEBANG = re.compile(r"#!")
SYNTAX = re.compile(r"#\s*syntax=\S")
SPDX = re.compile(r"#\s*SPDX-License-Identifier:")
HADOLINT = re.compile(r"#\s*hadolint\s+(global\s+)?ignore=[A-Za-z0-9,]+\s*$")
PINNED_USES = re.compile(r"^\s*(-\s+)?uses:\s+\S+@[0-9a-f]{40}\s+#\s*v\d+(\.\d+)*\s*$")
BLOCK_SCALAR = re.compile(r"(:|^\s*-|^)\s*[|>][-+0-9]*\s*(#.*)?$")


def allowed(comment):
    return any(p.match(comment) for p in (SHEBANG, SYNTAX, SPDX))


def hash_index(line, quote_starts):
    quote = None
    i = 0
    while i < len(line):
        c = line[i]
        if quote:
            if c == "\\" and quote == '"':
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'" and (i == 0 or line[i - 1] in quote_starts):
            quote = c
        elif c == "#" and (i == 0 or line[i - 1] in " \t"):
            return i
        i += 1
    return -1


def scan_yaml(lines):
    found = []
    block_indent = None
    for n, line in enumerate(lines, 1):
        indent = len(line) - len(line.lstrip())
        if block_indent is not None:
            if not line.strip() or indent > block_indent:
                continue
            block_indent = None
        i = hash_index(line, " \t[{,:")
        if i >= 0 and not allowed(line[i:]) and not PINNED_USES.match(line):
            found.append(n)
        code = line[:i] if i >= 0 else line
        if BLOCK_SCALAR.search(code.rstrip()):
            block_indent = indent
    return found


def scan_toml(lines):
    found = []
    multi = None
    for n, line in enumerate(lines, 1):
        i = 0
        quote = None
        while i < len(line):
            if multi:
                if line.startswith(multi, i):
                    i += 3
                    multi = None
                    continue
                if multi == '"""' and line[i] == "\\":
                    i += 1
                i += 1
                continue
            c = line[i]
            if quote:
                if c == "\\" and quote == '"':
                    i += 1
                elif c == quote:
                    quote = None
            elif line.startswith('"""', i) or line.startswith("'''", i):
                multi = line[i:i + 3]
                i += 3
                continue
            elif c in "\"'":
                quote = c
            elif c == "#":
                if not allowed(line[i:]):
                    found.append(n)
                break
            i += 1
    return found


def scan_xml(lines):
    found = []
    text = "\n".join(lines)
    pos = 0
    while True:
        start = text.find("<!--", pos)
        if start < 0:
            return found
        end = text.find("-->", start + 4)
        end = len(text) if end < 0 else end + 3
        if not re.match(r"<!--\s*SPDX-License-Identifier:", text[start:end]):
            found.append(text.count("\n", 0, start) + 1)
        pos = end


def scan_dockerfile(lines):
    found = []
    for n, line in enumerate(lines, 1):
        s = line.strip()
        if s.startswith("#") and not allowed(s) and not HADOLINT.match(s):
            found.append(n)
    return found


def scan_justfile(lines):
    found = []
    for n, line in enumerate(lines, 1):
        i = hash_index(line, " \t([{,:=+")
        if i >= 0 and not (allowed(line[i:]) and not line[:i].strip()):
            found.append(n)
    return found


def in_workflows(rel):
    return rel.startswith(".github/workflows/")


TYPES = [
    (lambda rel, name: in_workflows(rel) or name.endswith((".yaml", ".yml")), scan_yaml),
    (lambda rel, name: name.endswith(".toml"), scan_toml),
    (lambda rel, name: name.endswith(".xml"), scan_xml),
    (lambda rel, name: name == "Dockerfile", scan_dockerfile),
    (lambda rel, name: name == "justfile", scan_justfile),
]


def scanner_for(rel):
    name = os.path.basename(rel)
    for match, scan in TYPES:
        if match(rel, name):
            return scan
    return None


def main(root):
    hits = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
        for f in sorted(filenames):
            path = os.path.join(dirpath, f)
            rel = os.path.relpath(path, root).replace(os.sep, "/")
            scan = scanner_for(rel)
            if scan is None:
                continue
            with open(path, encoding="utf-8", errors="replace") as fh:
                lines = fh.read().split("\n")
            for n in scan(lines):
                hits.append("%s:%d: %s" % (rel, n, lines[n - 1].strip()))
    for h in hits:
        print(h)
    if hits:
        print("%d comment line(s) found" % len(hits))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else "."))
