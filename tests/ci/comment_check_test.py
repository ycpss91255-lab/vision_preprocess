import os
import shutil
import subprocess
import sys
import tempfile

SHA = "0123456789abcdef0123456789abcdef01234567"
CHECKER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "comment_check.py")

DIRTY = [
    ("yaml full line", {"a.yaml": "key: 1\n# note\nother: 2\n"}, "a.yaml", 2),
    ("yaml trailing", {"a.yaml": "key: 1\nother: 2  # note\n"}, "a.yaml", 2),
    ("yaml indented", {"a.yaml": "top:\n  a: 1\n  # note\n  b: 2\n"}, "a.yaml", 3),
    ("yml", {"b.yml": "x: 1\ny: 2\n# note\n"}, "b.yml", 3),
    ("param yaml in module config", {"modules/m/config/m.param.yaml": "/**:\n  ros__parameters:\n    # note\n    rate: 1\n"},
     "modules/m/config/m.param.yaml", 3),
    ("toml full line", {"c.toml": "[a]\n# note\nb = 1\n"}, "c.toml", 2),
    ("toml trailing", {"c.toml": "[a]\nb = 1 # note\n"}, "c.toml", 2),
    ("toml after string", {"c.toml": "[a]\nb = \"x # y\" # note\n"}, "c.toml", 2),
    ("xml single line", {"package.xml": "<?xml version=\"1.0\"?>\n<package>\n  <!-- note -->\n</package>\n"},
     "package.xml", 3),
    ("xml multi line", {"launch/x.launch.xml": "<launch>\n  <node/>\n  <!--\n    note\n  -->\n</launch>\n"},
     "launch/x.launch.xml", 3),
    ("xml trailing", {"d.xml": "<a>\n  <b/> <!-- note -->\n</a>\n"}, "d.xml", 2),
    ("Dockerfile", {"Dockerfile": "# syntax=docker/dockerfile:1\nFROM scratch\n# note\nCOPY a /a\n"}, "Dockerfile", 3),
    ("module Dockerfile", {"modules/m/Dockerfile": "FROM scratch\n    # note\nCOPY a /a\n"}, "modules/m/Dockerfile", 2),
    ("justfile above recipe", {"justfile": "x := \"1\"\n\n# note\nbuild:\n    echo hi\n"}, "justfile", 3),
    ("justfile trailing", {"modules/m/justfile": "build:\n    echo hi\n\nlint: build # note\n    true\n"},
     "modules/m/justfile", 4),
    ("workflow yaml", {".github/workflows/main.yaml": "name: ci\non: push\njobs:\n  a:\n    # note\n    runs-on: x\n"},
     ".github/workflows/main.yaml", 5),
    ("hadolint directive with trailing text", {"modules/m/Dockerfile": "FROM scratch\n# hadolint ignore=DL3008 # pin later\nRUN true\n"},
     "modules/m/Dockerfile", 2),
    ("uses pinned to a tag with version marker", {".github/workflows/pin.yaml": "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4 # v4\n"},
     ".github/workflows/pin.yaml", 4),
    ("uses pinned to a short sha with version marker", {".github/workflows/short.yaml": "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@0123456 # v4\n"},
     ".github/workflows/short.yaml", 4),
    ("uses pinned to a sha with non-version text", {".github/workflows/sha.yaml": "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@" + SHA + " # pinned for safety\n"},
     ".github/workflows/sha.yaml", 4),
    ("version marker on a line that is not uses", {"e.yaml": "image: x\ntag: abc # v4\n"}, "e.yaml", 2),
    ("workflow without yaml extension", {".github/workflows/extra": "name: ci\n# note\n"}, ".github/workflows/extra", 2),
    ("yaml trailing comment shaped like # syntax=", {"f.yaml": "k: 1\nother: 2 # syntax=x\n"}, "f.yaml", 2),
    ("yaml #! after the first line", {"g.yaml": "k: 1\n#! note\n"}, "g.yaml", 2),
    ("yaml trailing comment shaped like SPDX", {"h.yaml": "k: 1 # SPDX-License-Identifier: MIT\n"}, "h.yaml", 1),
    ("toml trailing comment shaped like # syntax=", {"g.toml": "[a]\nb = 1 # syntax=x\n"}, "g.toml", 2),
    ("Dockerfile # syntax= after an instruction", {"modules/n/Dockerfile": "FROM scratch\n# syntax=docker/dockerfile:1\n"},
     "modules/n/Dockerfile", 2),
    ("Dockerfile #! line", {"modules/o/Dockerfile": "FROM scratch\n#! note\nRUN true\n"}, "modules/o/Dockerfile", 2),
    ("Dockerfile trailing shell comment", {"modules/p/Dockerfile": "FROM scratch\nRUN apt-get update # refresh\n"},
     "modules/p/Dockerfile", 2),
    ("Dockerfile trailing comment in a continuation", {"modules/q/Dockerfile": "FROM scratch\nRUN a \\\n    && b # note \\\n    && c\n"},
     "modules/q/Dockerfile", 3),
    ("justfile #! outside a recipe", {"modules/r/justfile": "x := \"1\"\n#! note\nbuild:\n    true\n"},
     "modules/r/justfile", 2),
    ("justfile #! after the first recipe line", {"modules/s/justfile": "build:\n    true\n    #! note\n"},
     "modules/s/justfile", 3),
    ("justfile own-line # syntax=", {"modules/t/justfile": "# syntax=x\nbuild:\n    true\n"}, "modules/t/justfile", 1),
    ("rust line comment", {"src/a.rs": "fn a() {}\n// note\nfn b() {}\n"}, "src/a.rs", 2),
    ("rust indented line comment", {"src/b.rs": "fn a() {\n    // note\n    let x = 1;\n}\n"}, "src/b.rs", 2),
    ("rust trailing line comment", {"src/c.rs": "fn a() {\n    let x = 1; // note\n}\n"}, "src/c.rs", 2),
    ("rust outer doc comment", {"src/d.rs": "fn a() {}\n/// note\npub fn b() {}\n"}, "src/d.rs", 2),
    ("rust inner doc comment", {"src/e.rs": "//! note\npub fn a() {}\n"}, "src/e.rs", 1),
    ("rust four slashes", {"src/f.rs": "fn a() {}\n//// note\n"}, "src/f.rs", 2),
    ("rust block comment one line", {"src/g.rs": "fn a() {}\n/* note */\nfn b() {}\n"}, "src/g.rs", 2),
    ("rust block comment multi line", {"src/h.rs": "fn a() {}\n\n/*\n  note\n*/\nfn b() {}\n"}, "src/h.rs", 3),
    ("rust trailing block comment", {"src/i.rs": "fn a() {\n    let x = 1; /* note */\n}\n"}, "src/i.rs", 2),
    ("rust inline block comment before code", {"src/j.rs": "fn a() {\n    let x = /* note */ 1;\n}\n"}, "src/j.rs", 2),
    ("rust outer block doc comment", {"src/k.rs": "/** note */\npub fn a() {}\n"}, "src/k.rs", 1),
    ("rust inner block doc comment", {"src/l.rs": "fn a() {}\n/*! note\n */\n"}, "src/l.rs", 2),
    ("rust nested block comment", {"src/m.rs": "fn a() {}\n/* a\n/* b */\nc */\nfn b() {}\n"}, "src/m.rs", 2),
    ("rust comment after a nested block comment holding a quote", {"src/x.rs": "fn a() {}\n/* a /* b */ \"c */\nfn b() {}\n// note\n"},
     "src/x.rs", 4),
    ("rust comment after string with //", {"src/n.rs": "fn a() {\n    let u = \"https://example.com\"; // note\n}\n"},
     "src/n.rs", 2),
    ("rust comment after string with escaped quote", {"src/o.rs": "fn a() {\n    let s = \"a \\\" // b\"; // note\n}\n"},
     "src/o.rs", 2),
    ("rust comment after char literal of a double quote", {"src/p.rs": "fn a() {\n    let c = '\"'; // note\n}\n"},
     "src/p.rs", 2),
    ("rust comment after escaped single quote char", {"src/q.rs": "fn a() {\n    let c = '\\''; // note\n}\n"},
     "src/q.rs", 2),
    ("rust comment after lifetime", {"src/r.rs": "fn a<'x>(s: &'x str) -> &'x str {\n    s // note\n}\n"},
     "src/r.rs", 2),
    ("rust comment after raw string", {"src/s.rs": "fn a() {\n    let r = r#\"a \" // b\"#; // note\n}\n"},
     "src/s.rs", 2),
    ("rust comment after multi-line string", {"src/t.rs": "fn a() {\n    let s = \"x\n// y\n\"; // note\n}\n"},
     "src/t.rs", 4),
    ("rust comment after multi-line raw string", {"src/u.rs": "fn a() {\n    let s = r##\"x \"#\n// y\n\"##; /* note */\n}\n"},
     "src/u.rs", 4),
    ("rust comment after byte string and byte char", {"src/v.rs": "fn a() {\n    let b = (b\"//\", b'\"'); // note\n}\n"},
     "src/v.rs", 2),
    ("rust comment after c raw string ending in a backslash", {"src/y.rs": "fn a() {\n    let s = cr\"\\\"; // note\n    let t = \"x\";\n}\n"},
     "src/y.rs", 2),
    ("rust trailing comment shaped like SPDX", {"src/w.rs": "fn a() {} // SPDX-License-Identifier: MIT\n"}, "src/w.rs", 1),
    ("rust test crate comment", {"modules/m/tests/x.rs": "#[test]\nfn t() {\n    // note\n}\n"},
     "modules/m/tests/x.rs", 3),
    ("rust comment in another fixture directory", {"modules/frame_source/test/fixtures/other/x.rs": "fn a() {}\n// note\n"},
     "modules/frame_source/test/fixtures/other/x.rs", 2),
    ("rust comment in a sibling directory sharing the param_lint prefix",
     {"modules/frame_source/test/fixtures/param_lint_extra/x.rs": "fn a() {}\n// note\n"},
     "modules/frame_source/test/fixtures/param_lint_extra/x.rs", 2),
    ("rust comment in a param_lint directory of another module",
     {"modules/m/test/fixtures/param_lint/x.rs": "fn a() {}\n// note\n"}, "modules/m/test/fixtures/param_lint/x.rs", 2),
    ("sh full line", {"s/a.sh": "#!/bin/sh\necho hi\n# note\n"}, "s/a.sh", 3),
    ("sh indented in a function", {"s/b.sh": "f() {\n  # note\n  true\n}\n"}, "s/b.sh", 2),
    ("sh trailing", {"s/c.sh": "echo hi # note\n"}, "s/c.sh", 1),
    ("sh trailing after a string with #", {"s/d.sh": "echo \"a # b\" 'c # d' # note\n"}, "s/d.sh", 1),
    ("sh trailing after $# and ${#x}", {"s/e.sh": "[ \"$#\" -eq ${#x} ] # note\n"}, "s/e.sh", 1),
    ("sh trailing after ${x#y} and ${x##*/}", {"s/f.sh": "y=${x#*.} z=${x##*/} # note\n"}, "s/f.sh", 1),
    ("sh after a heredoc ends", {"s/g.sh": "cat <<EOF\nx # y\nEOF\n# note\n"}, "s/g.sh", 4),
    ("sh after a quoted heredoc ends", {"s/h.sh": "cat <<'EOF'\n# y\nEOF\necho hi # note\n"}, "s/h.sh", 4),
    ("sh after a multi-line single-quoted string", {"s/i.sh": "awk '\n  { print }\n' f # note\n"}, "s/i.sh", 3),
    ("sh #! after the first line", {"s/j.sh": "#!/bin/sh\n#! note\ntrue\n"}, "s/j.sh", 2),
    ("sh shellcheck directive with trailing text",
     {"s/k.sh": "#!/bin/sh\n# shellcheck disable=SC2016 # awk, not shell\nawk '{ print $1 }' f\n"}, "s/k.sh", 2),
    ("sh text that only mentions shellcheck", {"s/l.sh": "# shellcheck is noisy here\ntrue\n"}, "s/l.sh", 1),
    ("sh trailing comment shaped like SPDX", {"s/m.sh": "true # SPDX-License-Identifier: MIT\n"}, "s/m.sh", 1),
    ("bash full line", {"s/n.bash": "x=1\n# note\n"}, "s/n.bash", 2),
    ("bash trailing in a function", {"s/o.bash": "f() {\n  local a=1 # note\n}\n"}, "s/o.bash", 2),
    ("sh after $() with nested quotes inside a string", {"s/p.sh": "x=\"$(echo \"it's\")\"\n# note\n"}, "s/p.sh", 2),
    ("sh after an arithmetic shift by a variable", {"s/q.sh": "echo $((a<<b))\n# note\n"}, "s/q.sh", 2),
    ("sh after an (( )) shift by a variable", {"s/r.sh": "(( x << n ))\n# note\n"}, "s/r.sh", 2),
    ("sh after a heredoc whose word has -", {"s/s.sh": "cat <<END-X\nbody\nEND-X\n# note\n"}, "s/s.sh", 4),
    ("bats full line in a test", {"t/a.bats": "#!/usr/bin/env bats\n\n@test \"x\" {\n  # note\n  run true\n}\n"},
     "t/a.bats", 4),
    ("bats trailing after a test name with #", {"t/b.bats": "@test \"a # b\" { # note\n  true\n}\n"}, "t/b.bats", 1),
    ("bats above a test", {"t/c.bats": "load helper\n\n# note\n@test \"x\" {\n  true\n}\n"}, "t/c.bats", 3),
    ("py full line", {"p/a.py": "#!/usr/bin/env python3\nimport os\n# note\n"}, "p/a.py", 3),
    ("py indented", {"p/b.py": "def f():\n    # note\n    return 1\n"}, "p/b.py", 2),
    ("py trailing", {"p/c.py": "x = 1  # note\n"}, "p/c.py", 1),
    ("py trailing after a string with #", {"p/d.py": "x = \"a # b\" + 'c # d'  # note\n"}, "p/d.py", 1),
    ("py trailing after an escaped quote", {"p/e.py": "x = \"say \\\" # here\"  # note\n"}, "p/e.py", 1),
    ("py after a triple-quoted string ends", {"p/f.py": "x = \"\"\"\n# inside\n\"\"\"  # note\n"}, "p/f.py", 3),
    ("py #! after the first line", {"p/g.py": "import os\n#! note\n"}, "p/g.py", 2),
]

CLEAN = {
    "src/lib.rs": (
        "// SPDX-License-Identifier: Apache-2.0\n"
        "#![allow(dead_code)]\n"
        "pub fn f<'a>(s: &'a str) -> &'static str {\n"
        "    let url = \"https://example.com/a\";\n"
        "    let c = '/';\n"
        "    let q = '\"';\n"
        "    let e = '\\'';\n"
        "    let esc = \"say \\\" // here\";\n"
        "    let blk = \"/* not */\";\n"
        "    let raw = r\"C:\\//x\";\n"
        "    let hashed = r#\"a \" // b /* c */\"#;\n"
        "    let deep = r##\"x \"# // y\"##;\n"
        "    let bytes = (b\"//\", b'/', br#\"/* z */\"#);\n"
        "    let cstr = (c\"//\", cr#\"a \" // b /* c */\"#);\n"
        "    let multi = \"first\n"
        "// second\n"
        "/* third */\";\n"
        "    let raw_multi = r#\"\n"
        "// inside\n"
        "\"#;\n"
        "    let n = 8 / 2;\n"
        "    let mut m = 8;\n"
        "    m /= 2;\n"
        "    let _ = (s, url, c, q, e, esc, blk, raw, hashed, deep, bytes, cstr, multi, raw_multi, n, m);\n"
        "    \"done\"\n"
        "}\n"
    ),
    "modules/m/tests/t.rs": "#[test]\nfn t() {\n    assert_eq!(\"a//b\".len(), 4);\n}\n",
    "a.yaml": (
        "url: \"https://example.com/a#frag\"\n"
        "single: 'x # y'\n"
        "color: \"#ffffff\"\n"
        "plain: a#b\n"
        "list: [\"#1\", '#2']\n"
        "block: |\n"
        "  echo \"x # y\"\n"
        "folded: >\n"
        "  text\n"
        "doubled: 'it''s # here'\n"
        "spanning: \"first\n"
        "  # second\"\n"
    ),
    "b.yml": "k: \"v # w\"\n",
    "c.toml": (
        "# SPDX-License-Identifier: Apache-2.0\n"
        "[a]\n"
        "url = \"https://example.com/#x\"\n"
        "lit = 'x # y'\n"
        "esc = \"say \\\"#\\\" here\"\n"
        "multi = \"\"\"\n"
        "# inside a string\n"
        "\"\"\"\n"
        "rules = [\"string:#a\", 'b # c']\n"
    ),
    "package.xml": (
        "<?xml version=\"1.0\"?>\n"
        "<package format=\"3\">\n"
        "  <name>x#y</name>\n"
        "  <url>https://example.com/#a</url>\n"
        "  <description>a -- b</description>\n"
        "</package>\n"
    ),
    "launch/x.launch.xml": "<launch>\n  <arg name=\"c\" default=\"#00ff00\"/>\n</launch>\n",
    "Dockerfile": (
        "# syntax=docker/dockerfile:1\n"
        "# SPDX-License-Identifier: Apache-2.0\n"
        "FROM scratch AS a\n"
        "RUN echo \"a # b\"\n"
        "ENV URL=https://example.com/#x\n"
        "LABEL c=\"#1\"\n"
        "# hadolint ignore=DL3008,DL3015\n"
        "RUN true\n"
        "# hadolint global ignore=DL3059\n"
        "RUN echo \"a # b\" \\\n"
        "    && grep -v '^ *#' /f\n"
        "CMD [\"sh\", \"-c\", \"echo # x\"]\n"
    ),
    "modules/m/Dockerfile": "FROM scratch\nRUN echo '#x'\n",
    "justfile": (
        "#!/usr/bin/env -S just --justfile\n"
        "url := \"https://example.com/#x\"\n"
        "\n"
        "build:\n"
        "    echo \"#x\"\n"
        "\n"
        "script:\n"
        "    #!/usr/bin/env bash\n"
        "    echo '# not a comment'\n"
    ),
    "modules/m/justfile": "lint:\n    echo 'a # b'\n",
    ".github/workflows/main.yaml": (
        "name: ci\n"
        "on: push\n"
        "jobs:\n"
        "  a:\n"
        "    runs-on: ubuntu-latest\n"
        "    steps:\n"
        "      - uses: actions/checkout@v7\n"
        "      - run: echo \"needs # results\"\n"
        "      - uses: actions/setup-python@" + SHA + " # v5\n"
        "      - uses: actions/cache@" + SHA + " # v4.2.2\n"
    ),
    "s/a.sh": (
        "#!/bin/sh\n"
        "# SPDX-License-Identifier: Apache-2.0\n"
        "# shellcheck disable=SC2016\n"
        "if [ \"$#\" -eq 0 ]; then\n"
        "  n=${#x}\n"
        "  # shellcheck disable=SC2086,SC2034\n"
        "  echo $n\n"
        "fi\n"
        "echo \"a # b\" 'c # d' a#b \\# x\n"
        "url=https://example.com/#x\n"
        "y=${p#*.} z=${p##*/} w=${p%#*}\n"
        "case $y in *#*) true ;; esac\n"
        "grep '^ *#' f\n"
        "cat <<EOF\n"
        "# inside a heredoc ${y#a}\n"
        "EOF\n"
        "cat <<'YAML'\n"
        "# inside a quoted heredoc\n"
        "YAML\n"
        "cat <<-EOF\n"
        "\t# inside a tab heredoc\n"
        "\tEOF\n"
        "awk '\n"
        "# inside a multi-line string\n"
        "{ print }\n"
        "' f\n"
        "echo \"first\n"
        "# second\"\n"
        "grep -q x <<<\"# here\"\n"
    ),
    "s/b.bash": (
        "#!/usr/bin/env bash\n"
        "# shellcheck source=./lib.bash\n"
        "# shellcheck shell=bash\n"
        "f() {\n"
        "  local s=\"${1#*.}\"\n"
        "  echo \"${#s}\" $'a # b'\n"
        "}\n"
    ),
    "s/c.sh": (
        "echo \"$(echo \"a # b\")\" \"`echo \"c # d\"`\"\n"
        "echo ${y:- #z} \"${y:-a #b}\"\n"
        "[[ $x == a\\ #b ]]\n"
        "cat <<'EOF.txt'\n"
        "# inside a heredoc whose word has .\n"
        "EOF.txt\n"
    ),
    "t/a.bats": (
        "#!/usr/bin/env bats\n"
        "\n"
        "load helper\n"
        "\n"
        "@test \"name with # inside\" {\n"
        "  run echo \"#x\"\n"
        "  [ \"$output\" = '#x' ]\n"
        "  [ \"$#\" -eq 0 ]\n"
        "}\n"
    ),
    "p/a.py": (
        "#!/usr/bin/env python3\n"
        "# SPDX-License-Identifier: Apache-2.0\n"
        "import re\n"
        "\n"
        "A = \"#x\"\n"
        "B = 'y # z'\n"
        "C = \"\"\"\n"
        "# inside a docstring\n"
        "\"\"\"\n"
        "D = '''\n"
        "# also inside\n"
        "'''\n"
        "E = re.compile(r\"^\\s*#\")\n"
        "F = f\"{A}#{B}\"\n"
        "G = \"say \\\" # still a string\"\n"
        "\n"
        "\n"
        "def f():\n"
        "    \"\"\"doc # x\"\"\"\n"
        "    return \"\"\"a # b\"\"\"\n"
    ),
}

VENDORED = {
    ".base/a.yaml": "# vendored note\nk: 1\n",
    ".base/justfile": "# vendored note\nx:\n    true\n",
    ".base/Dockerfile": "FROM scratch\n# vendored note\n",
    ".base/sub/p.xml": "<a><!-- vendored --></a>\n",
    ".base/c.toml": "# vendored note\n",
    ".base/src/v.rs": "// vendored note\nfn v() {}\n",
    ".base/s/a.sh": "# vendored note\ntrue\n",
    ".base/t/a.bats": "# vendored note\n",
    ".base/p/a.py": "# vendored note\n",
}

PARAM_LINT_FIXTURES = {
    "modules/frame_source/test/fixtures/param_lint/violation/after_block_comment.rs": (
        "/* note */\nnode.declare_parameter(\"a\").default(1);\n"
    ),
    "modules/frame_source/test/fixtures/param_lint/clean/in_comments.rs": (
        "// node.declare_parameter(\"a\").default(1)\n/// doc\n//! inner\n"
    ),
}

BUILD_OUTPUT = {
    "target/a.toml": "# build output\n",
    "modules/m/target/debug/b.yaml": "# build output\n",
    "modules/m/core/target/Dockerfile": "FROM scratch\n# build output\n",
    ".git/c.yaml": "# git data\n",
    ".git/modules/x/justfile": "# git data\n",
    "modules/m/target/debug/build/out.rs": "// build output\n",
    ".git/hooks/pre-commit.sh": "# git data\n",
    "modules/m/target/b.py": "# build output\n",
}

results = []


def check(desc, fn):
    try:
        ok, why = fn()
    except Exception as e:
        ok, why = False, "%s: %s" % (type(e).__name__, e)
    results.append(ok)
    print("%s  %s%s" % ("PASS" if ok else "FAIL", desc, "" if ok or not why else "\n      " + why))


def run_on(files):
    root = os.path.realpath(tempfile.mkdtemp(prefix="comment_check_fixture_"))
    try:
        for rel, text in files.items():
            path = os.path.join(root, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
        r = subprocess.run([sys.executable, "-I", CHECKER, root], cwd=root, capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr
    finally:
        shutil.rmtree(root, ignore_errors=True)


def t_checker_exists():
    return os.path.isfile(CHECKER), "missing %s" % os.path.relpath(CHECKER)


def dirty_case(files, rel, line):
    def t():
        rc, out = run_on(files)
        want = "%s:%d" % (rel, line)
        if rc == 0:
            return False, "exit 0 on a fixture with a comment at %s" % want
        if want not in out:
            return False, "exit %d but output lacks %r: %s" % (rc, want, out.strip()[-400:])
        return True, ""
    return t


def t_all_dirty_listed():
    files, wants = {}, {}
    for _, fx, rel, line in DIRTY:
        files.update(fx)
        wants[rel] = "%s:%d" % (rel, line)
    wants = list(wants.values())
    rc, out = run_on(files)
    missing = [w for w in wants if w not in out]
    return rc != 0 and not missing, "exit %d, missing %s" % (rc, missing)


def t_clean_passes():
    rc, out = run_on(CLEAN)
    return rc == 0, "exit %d on the clean fixture: %s" % (rc, out.strip()[-600:])


def t_vendored_skipped():
    files = dict(CLEAN)
    files.update(VENDORED)
    rc, out = run_on(files)
    return rc == 0 and ".base" not in out, "exit %d with comments only under .base/: %s" % (rc, out.strip()[-400:])


def t_param_lint_fixtures_skipped():
    files = dict(CLEAN)
    files.update(PARAM_LINT_FIXTURES)
    rc, out = run_on(files)
    return rc == 0 and "param_lint" not in out, "exit %d with comments only under the param_lint fixtures: %s" % (
        rc, out.strip()[-400:])


def t_build_output_and_git_skipped():
    files = dict(CLEAN)
    files.update(BUILD_OUTPUT)
    rc, out = run_on(files)
    leaked = [p for p in BUILD_OUTPUT if p in out]
    return rc == 0 and not leaked, "exit %d with comments only under .git/ and target/: %s" % (rc, out.strip()[-400:])


def t_empty_root_passes():
    rc, out = run_on({})
    return rc == 0, "exit %d on an empty tree: %s" % (rc, out.strip()[-400:])


CHECKS = [("checker tests/ci/comment_check.py exists", t_checker_exists)]
CHECKS += [("dirty fixture fails, lists file:line: " + d, dirty_case(fx, rel, line)) for d, fx, rel, line in DIRTY]
CHECKS += [
    ("dirty fixtures together: every file:line listed", t_all_dirty_listed),
    ("clean fixture passes (strings with # or //, char and raw string literals, lifetimes, heredocs with #, $#, ${#x}, ${x#y}, shebang, # syntax=, SPDX, hadolint, shellcheck, sha-pinned uses # vN)", t_clean_passes),
    ("comments under .base/ are skipped", t_vendored_skipped),
    ("comments under .git/ and any target/ are skipped", t_build_output_and_git_skipped),
    ("comments in .rs under modules/frame_source/test/fixtures/param_lint/ are skipped", t_param_lint_fixtures_skipped),
    ("empty tree passes", t_empty_root_passes),
]

if __name__ == "__main__":
    for desc, fn in CHECKS:
        check(desc, fn)
    failed = results.count(False)
    print("%d checks, %d failed" % (len(results), failed))
    sys.exit(1 if failed else 0)
