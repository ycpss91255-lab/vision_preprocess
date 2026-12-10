import io
import os
import re
import sys
import tokenize

SKIP_DIRS = {".base", ".git", "target"}
SHEBANG = re.compile(r"#!")
SYNTAX = re.compile(r"#\s*syntax=\S")
SPDX = re.compile(r"#\s*SPDX-License-Identifier:")
HADOLINT = re.compile(r"#\s*hadolint\s+(global\s+)?ignore=[A-Za-z0-9,]+\s*$")
PINNED_USES = re.compile(r"^\s*(-\s+)?uses:\s+\S+@[0-9a-f]{40}\s+#\s*v\d+(\.\d+)*\s*$")
BLOCK_SCALAR = re.compile(r"(:|^\s*-|^)\s*[|>][-+0-9]*\s*(#.*)?$")
SHELLCHECK = re.compile(r"#\s*shellcheck\s+[a-z-]+=\S+(\s+[a-z-]+=\S+)*\s*$")
HEREDOC = re.compile(r"<<(-?)[ \t]*(?:'([^']*)'|\"([^\"]*)\"|\\?([^\s;&|()<>'\"`]+))")
SH_BREAKS = " \t;&|()<>"
SH_CODE = {None, "$(", "(", "`"}
SH_ARITH = {"$((", "((", "arith("}
SH_CLOSE = {"$(": ")", "(": ")", "`": "`", "$((": "))", "((": "))", "arith(": ")",
            "${": "}", '"': '"', "$'": "'", "'": "'"}
SH_EXPAND = ("$((", "$(", "${", "`")
SH_OPEN = {"code": SH_EXPAND + ("$'", '"', "'"), "arith": SH_EXPAND + ('"', "'"),
           "${": SH_EXPAND + ("$'", '"', "'"), '"': SH_EXPAND, "'": (), "$'": ()}


def allowed(line, i, n):
    if line[:i].strip():
        return False
    return bool(SPDX.match(line, i)) or (n == 1 and i == 0 and bool(SHEBANG.match(line)))


def indented(line):
    return line[:1] in (" ", "\t")


def hash_index(line, quote_starts, quote=None):
    i = 0
    while i < len(line):
        c = line[i]
        if quote:
            if c == "\\" and quote == '"':
                i += 1
            elif c == "'" and quote == "'" and line.startswith("''", i):
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'" and (i == 0 or line[i - 1] in quote_starts):
            quote = c
        elif c == "#" and (i == 0 or line[i - 1] in " \t"):
            return i, quote
        i += 1
    return -1, quote


def scan_yaml(lines):
    found = []
    block_indent = None
    quote = None
    for n, line in enumerate(lines, 1):
        indent = len(line) - len(line.lstrip())
        if block_indent is not None:
            if not line.strip() or indent > block_indent:
                continue
            block_indent = None
        i, quote = hash_index(line, " \t[{,:", quote)
        if i >= 0 and not allowed(line, i, n) and not PINNED_USES.match(line):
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
                if not allowed(line, i, n):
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
    header = True
    for n, line in enumerate(lines, 1):
        s = line.strip()
        directive = header and bool(SYNTAX.match(s))
        header = directive
        if s.startswith("#"):
            if not (directive or allowed(line, line.index("#"), n) or HADOLINT.match(s)):
                found.append(n)
        elif hash_index(line, " \t[=,")[0] >= 0:
            found.append(n)
    return found


def scan_justfile(lines):
    found = []
    prev = None
    for n, line in enumerate(lines, 1):
        i = hash_index(line, " \t([{,:=+")[0]
        recipe_start = indented(line) and prev is not None and not (indented(prev) or prev.startswith("#"))
        shebang = recipe_start and line[i:].startswith("#!") and not line[:i].strip()
        if i >= 0 and not (allowed(line, i, n) or shebang):
            found.append(n)
        if line.strip():
            prev = line
    return found


RS_SPDX = re.compile(r"//\s*SPDX-License-Identifier:")
RS_RAW = re.compile(r"[bc]?r(#*)\"")
RS_CHAR = re.compile(r"b?'(\\(x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]*\}|.)|[^\\'\n])'")


def rs_line_end(text, i):
    end = text.find("\n", i)
    return len(text) if end < 0 else end


def rs_block_end(text, i):
    depth = 0
    while i < len(text):
        if text.startswith("/*", i):
            depth += 1
            i += 2
        elif text.startswith("*/", i):
            depth -= 1
            i += 2
            if depth == 0:
                break
        else:
            i += 1
    return i


def rs_raw_end(text, raw):
    end = text.find('"' + raw.group(1), raw.end())
    return len(text) if end < 0 else end + 1 + len(raw.group(1))


def rs_string_end(text, i):
    i += 1
    while i < len(text) and text[i] != '"':
        i += 2 if text[i] == "\\" else 1
    return i + 1


def rs_after_ident(text, i):
    return i > 0 and (text[i - 1].isalnum() or text[i - 1] == "_")


def scan_rs(lines):
    found = []
    text = "\n".join(lines)
    i = 0
    while i < len(text):
        if text.startswith(("//", "/*"), i):
            n = text.count("\n", 0, i) + 1
            line_start = text.rfind("\n", 0, i) + 1
            spdx = not text[line_start:i].strip() and RS_SPDX.match(text, i)
            if not spdx and n not in found[-1:]:
                found.append(n)
            i = rs_line_end(text, i) if text[i + 1] == "/" else rs_block_end(text, i)
            continue
        literal = not rs_after_ident(text, i)
        raw = literal and RS_RAW.match(text, i)
        char = literal and RS_CHAR.match(text, i)
        if raw:
            i = rs_raw_end(text, raw)
        elif char:
            i = char.end()
        elif text[i] == '"':
            i = rs_string_end(text, i)
        else:
            i += 1
    return found


def shell_group(top):
    if top in SH_CODE:
        return "code"
    if top in SH_ARITH:
        return "arith"
    return top


def shell_opener(line, i, top, word_start):
    group = shell_group(top)
    opener = next((o for o in SH_OPEN[group] if line.startswith(o, i)), None)
    if opener or line[i] != "(":
        return opener
    if group == "arith":
        return "arith("
    if group == "code":
        return "((" if word_start and line.startswith("((", i) else "("
    return None


def scan_shell(lines):
    found = []
    stack = []
    heredocs = []
    for n, line in enumerate(lines, 1):
        if heredocs and (stack[-1] if stack else None) in SH_CODE:
            word, tabs = heredocs[0]
            if (line.lstrip("\t") if tabs else line) == word:
                heredocs.pop(0)
            continue
        i = 0
        word_start = True
        while i < len(line):
            top = stack[-1] if stack else None
            c = line[i]
            if c == "\\" and top != "'":
                i += 2
                word_start = False
                continue
            close = SH_CLOSE.get(top)
            if close and line.startswith(close, i):
                stack.pop()
                i += len(close)
                word_start = top == "("
                continue
            opener = shell_opener(line, i, top, word_start)
            if opener:
                stack.append(opener)
                i += len(opener)
                word_start = opener in ("$(", "(")
                continue
            if top in SH_CODE:
                if line.startswith("<<<", i):
                    i += 3
                    word_start = True
                    continue
                m = HEREDOC.match(line, i)
                if m:
                    word = next(g for g in m.group(2, 3, 4) if g is not None)
                    heredocs.append((word, bool(m.group(1))))
                    i = m.end()
                    word_start = False
                    continue
                if c == "#" and word_start:
                    own = not line[:i].strip()
                    if not (allowed(line, i, n) or (own and SHELLCHECK.match(line, i))):
                        found.append(n)
                    break
            word_start = c in SH_BREAKS
            i += 1
    return found


def scan_python(lines):
    found = []
    tokens = tokenize.generate_tokens(io.StringIO("\n".join(lines)).readline)
    try:
        for tok in tokens:
            if tok.type == tokenize.COMMENT:
                n, i = tok.start
                if not allowed(lines[n - 1], i, n):
                    found.append(n)
    except (tokenize.TokenError, SyntaxError):
        pass
    return found


def suffix(*suffixes):
    return lambda rel: rel.endswith(suffixes)


def named(name):
    return lambda rel: os.path.basename(rel) == name


def under(prefix):
    return lambda rel: rel.startswith(prefix)


def any_of(*matchers):
    return lambda rel: any(m(rel) for m in matchers)


def all_of(*matchers):
    return lambda rel: all(m(rel) for m in matchers)


def none_of(*matchers):
    return lambda rel: not any(m(rel) for m in matchers)


TYPES = [
    (any_of(under(".github/workflows/"), suffix(".yaml", ".yml")), scan_yaml),
    (suffix(".toml"), scan_toml),
    (suffix(".xml"), scan_xml),
    (named("Dockerfile"), scan_dockerfile),
    (named("justfile"), scan_justfile),
    (all_of(suffix(".rs"), none_of(under("modules/frame_source/test/fixtures/param_lint/"))), scan_rs),
    (suffix(".sh", ".bash", ".bats"), scan_shell),
    (suffix(".py"), scan_python),
]


def scanner_for(rel):
    for match, scan in TYPES:
        if match(rel):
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
