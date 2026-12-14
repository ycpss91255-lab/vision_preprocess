import datetime
import glob
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

CHANGELOG_DIR = "doc/changelog"
INDEX = CHANGELOG_DIR + "/CHANGELOG.md"
SERIES = CHANGELOG_DIR + "/v0.1.md"
RELEASE = "v0.1.0-rc1"
REPO_URL = "https://github.com/ycpss91255-lab/vision_preprocess"
CATEGORIES = ["BREAKING", "Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"]
ENTRY_CAP = 700
INDEX_GENERATOR = ".base/script/release/changelog_index.sh"
INDEX_BEGIN = "<!-- changelog-index: begin"
INDEX_END = "<!-- changelog-index: end -->"
TAG_RE = re.compile(r"^v(\d+)\.(\d+)\.(\d+)(-rc[1-9]\d*)?$")
HEADING_RE = re.compile(r"^## \[(v[^\]]+)\] - (\d{4}-\d{2}-\d{2})\s*$")
FEATURES = ["frame_source", "ONCE", "CONTINUOUS", "STOP", "max_age_ns", "depth", "camera_info", "runtime",
            "ghcr.io", "pipeline_scheduler"]
CARGO_WORKSPACE = "modules/frame_source/Cargo.toml"
CARGO_CRATES = ["modules/frame_source/core/Cargo.toml"]
CARGO_INHERITING = ["modules/frame_source/ros/Cargo.toml"]
PACKAGE_XMLS = ["modules/frame_source/ros/package.xml"]
PRIVATE_PATTERNS = [
    ("home directory path", re.compile(r"/home/|/Users/|[A-Za-z]:\\Users\\|(^|[\s`(\"'])~/")),
    ("email address other than a GitHub noreply", re.compile(r"[A-Za-z0-9._%+-]+@(?!users\.noreply\.github\.com\b)"
                                                             r"(?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,}\b")),
    ("root path of a local machine", re.compile(r"/root/|/mnt/[a-z]/")),
]

results = []


def check(desc, fn):
    try:
        ok, why = fn()
    except Exception as e:
        ok, why = False, "%s: %s" % (type(e).__name__, e)
    results.append(ok)
    print("%s  %s%s" % ("PASS" if ok else "FAIL", desc, "" if ok or not why else "\n      " + why))


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def headings(text):
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        m = HEADING_RE.match(line)
        if m:
            out.append((m.group(1), m.group(2), n))
    return out


def section(text, version):
    lines = text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if start is None:
            m = HEADING_RE.match(line)
            if m and m.group(1) == version:
                start = i + 1
        elif line.startswith("## ") or re.match(r"^\[[^\]]+\]: ", line):
            return lines[start:i]
    if start is None:
        raise ValueError("no '## [%s] - YYYY-MM-DD' heading" % version)
    return lines[start:]


def categories_in(lines):
    return [line[4:].strip() for line in lines if line.startswith("### ")]


def entries_in(lines):
    entries = []
    cur = None
    fenced = False
    for line in lines:
        if line.startswith("```"):
            fenced = not fenced
        if fenced:
            if cur is not None:
                cur.append(line)
            continue
        if line.startswith("### ") or line.startswith("## "):
            cur = None
            continue
        if line.startswith("- "):
            cur = [line]
            entries.append(cur)
        elif cur is not None and line.strip():
            cur.append(line)
    return [" ".join(" ".join(e).split()) for e in entries]


def bad_bullets(lines):
    bad = []
    fenced = False
    in_entry = False
    for line in lines:
        if line.startswith("```"):
            fenced = not fenced
        if fenced:
            continue
        if line.startswith("- "):
            in_entry = True
        elif not line.strip() or line.startswith("#"):
            in_entry = False
        elif re.match(r"^[*+] ", line) or (re.match(r"^\s+[-*+] ", line) and not in_entry):
            bad.append(line)
    return bad


def category_problems(lines):
    cats = categories_in(lines)
    if not cats:
        return "no ### category heading"
    unknown = [c for c in cats if c not in CATEGORIES]
    if unknown:
        return "category outside the locked roster %s: %s" % (CATEGORIES, unknown)
    dup = sorted({c for c in cats if cats.count(c) > 1})
    if dup:
        return "category heading opened twice: %s" % dup
    order = [CATEGORIES.index(c) for c in cats]
    if order != sorted(order):
        return "categories not in roster order: %s" % cats
    return None


def private_hits(text):
    hits = []
    for n, line in enumerate(text.splitlines(), 1):
        for what, rx in PRIVATE_PATTERNS:
            if rx.search(line):
                hits.append("line %d: %s" % (n, what))
    return hits


def toml_value(text, table, key):
    cur = None
    for line in text.splitlines():
        s = line.strip()
        m = re.match(r"^\[([^\[\]]+)\]$", s)
        if m:
            cur = m.group(1).strip()
            continue
        if cur == table:
            m = re.match(r'^%s\s*=\s*"([^"]*)"' % re.escape(key), s)
            if m:
                return m.group(1)
    return None


def toml_line(text, table, pattern):
    cur = None
    for line in text.splitlines():
        s = line.strip()
        m = re.match(r"^\[([^\[\]]+)\]$", s)
        if m:
            cur = m.group(1).strip()
            continue
        if cur == table and re.match(pattern, s):
            return True
    return False


def newest_version():
    hs = [h for h in headings(read(SERIES)) if TAG_RE.match(h[0])]
    if not hs:
        raise ValueError("%s has no released version heading" % SERIES)
    return hs[0][0]


def core_version(tag):
    m = TAG_RE.match(tag)
    return "%s.%s.%s" % m.group(1, 2, 3)


def t_files_exist():
    missing = [p for p in (INDEX, SERIES) if not os.path.isfile(p)]
    return not missing, "missing: %s" % missing


def t_index_links_every_series():
    text = read(INDEX)
    files = sorted(os.path.basename(p) for p in glob.glob(CHANGELOG_DIR + "/v*.md"))
    missing = [f for f in files if "](%s)" % f not in text]
    if missing:
        return False, "index does not link series files: %s" % missing
    linked = re.findall(r"\]\((v\d+\.\d+\.md)\)", text)
    dangling = [f for f in linked if f not in files]
    if dangling:
        return False, "index links series files that do not exist: %s" % dangling
    return bool(files), "no v0.Y series file under %s" % CHANGELOG_DIR


def t_index_names_v01():
    text = read(INDEX)
    return re.search(r"^- \*\*\[v0\.1\]\(v0\.1\.md\)\*\*", text, re.M) is not None, \
        "index has no '- **[v0.1](v0.1.md)**' row"


def index_block(text):
    lines = text.splitlines()
    begins = [i for i, line in enumerate(lines) if line.startswith(INDEX_BEGIN)]
    ends = [i for i, line in enumerate(lines) if line == INDEX_END]
    if len(begins) != 1 or len(ends) != 1 or ends[0] < begins[0]:
        raise ValueError("expected one '%s ...' line followed by one '%s' line" % (INDEX_BEGIN, INDEX_END))
    return lines[begins[0]:ends[0] + 1]


def t_index_is_generated_block():
    want = subprocess.run(["bash", INDEX_GENERATOR, CHANGELOG_DIR], capture_output=True, text=True, check=True)
    got = index_block(read(INDEX))
    return got == want.stdout.splitlines(), "index block differs from %s output:\n%s" % (INDEX_GENERATOR, want.stdout)


def t_series_points_at_index():
    text = read(SERIES)
    ok = text.startswith("# ") and "[changelog index](CHANGELOG.md)" in text
    return ok, "%s must open with a '# ' title and link back to [changelog index](CHANGELOG.md)" % SERIES


def t_series_files_hold_only_their_series():
    bad = []
    for path in glob.glob(CHANGELOG_DIR + "/v*.md"):
        series = os.path.basename(path)[:-3]
        for v, _, n in headings(read(path)):
            m = TAG_RE.match(v)
            if not m or "v%s.%s" % m.group(1, 2) != series:
                bad.append("%s:%d %s" % (path, n, v))
    return not bad, "version heading not a vX.Y.Z(-rcN) tag of its series file: %s" % bad


def t_unreleased_heading():
    text = read(SERIES)
    return re.search(r"^## \[Unreleased\]\s*$", text, re.M) is not None, \
        "%s has no '## [Unreleased]' heading" % SERIES


def t_release_heading():
    hs = [h for h in headings(read(SERIES)) if h[0] == RELEASE]
    if len(hs) != 1:
        return False, "expected exactly one '## [%s] - YYYY-MM-DD' heading, found %d" % (RELEASE, len(hs))
    datetime.date.fromisoformat(hs[0][1])
    return True, None


def t_release_categories():
    problem = category_problems(section(read(SERIES), RELEASE))
    return problem is None, problem


def t_release_entries():
    lines = section(read(SERIES), RELEASE)
    entries = entries_in(lines)
    if not entries:
        return False, "[%s] has no '- ' entry" % RELEASE
    long_ = ["%d chars: %s..." % (len(e), e[:60]) for e in entries if len(e) > ENTRY_CAP]
    if long_:
        return False, "entry over %d characters: %s" % (ENTRY_CAP, long_)
    unref = [e[:60] for e in entries if not re.search(r"#\d+", e)]
    if unref:
        return False, "entry without an issue/PR number: %s" % unref
    dup = sorted({e for e in entries if entries.count(e) > 1})
    if dup:
        return False, "entry repeated: %s" % [d[:60] for d in dup]
    bad = bad_bullets(lines)
    return not bad, "entry must open with '- ' at column 0: %s" % bad


def t_release_covers_features():
    body = "\n".join(section(read(SERIES), RELEASE))
    missing = [f for f in FEATURES if f not in body]
    return not missing, "[%s] does not mention: %s" % (RELEASE, missing)


def t_release_link():
    text = read(SERIES)
    rx = re.compile(r"^\[%s\]: %s/(releases/tag/%s|compare/\S+\.\.\.%s)\s*$"
                    % (re.escape(RELEASE), re.escape(REPO_URL), re.escape(RELEASE), re.escape(RELEASE)), re.M)
    return rx.search(text) is not None, "no '[%s]: %s/releases/tag/%s' link definition" % (RELEASE, REPO_URL, RELEASE)


def t_every_heading_has_link():
    bad = []
    for path in glob.glob(CHANGELOG_DIR + "/v*.md"):
        text = read(path)
        for v, _, _ in headings(text):
            if not re.search(r"^\[%s\]: %s/" % (re.escape(v), re.escape(REPO_URL)), text, re.M):
                bad.append("%s %s" % (path, v))
    return not bad, "version heading without a link definition to %s: %s" % (REPO_URL, bad)


def t_no_private_data():
    bad = []
    for path in sorted(glob.glob(CHANGELOG_DIR + "/*.md")):
        bad += ["%s %s" % (path, h) for h in private_hits(read(path))]
    return not bad, "; ".join(bad)


def t_cargo_versions_match_tag():
    want = core_version(newest_version())
    bad = []
    got = toml_value(read(CARGO_WORKSPACE), "workspace.package", "version")
    if got != want:
        bad.append("%s [workspace.package] version=%r" % (CARGO_WORKSPACE, got))
    for path in CARGO_CRATES:
        got = toml_value(read(path), "package", "version")
        if got != want:
            bad.append("%s [package] version=%r" % (path, got))
    for path in CARGO_INHERITING:
        if not toml_line(read(path), "package", r"^version\.workspace\s*=\s*true\b"):
            bad.append("%s does not inherit version.workspace" % path)
    return not bad, "want %s (the X.Y.Z of %s): %s" % (want, newest_version(), bad)


def t_package_xml_versions_match_tag():
    want = core_version(newest_version())
    bad = []
    for path in PACKAGE_XMLS:
        got = ET.parse(path).getroot().findtext("version")
        if got != want:
            bad.append("%s <version>%s</version>" % (path, got))
    return not bad, "want %s (the X.Y.Z of %s): %s" % (want, newest_version(), bad)


def t_every_manifest_is_listed():
    found = set(glob.glob("modules/*/Cargo.toml") + glob.glob("modules/*/*/Cargo.toml"))
    listed = set([CARGO_WORKSPACE] + CARGO_CRATES + CARGO_INHERITING)
    xmls = set(glob.glob("modules/*/*/package.xml") + glob.glob("modules/*/package.xml"))
    extra = sorted((found - listed) | (xmls - set(PACKAGE_XMLS)))
    return not extra, "manifest not covered by the version check: %s" % extra


def t_self_category_roster():
    cases = [
        (["### Added", "- x (#1)"], None),
        (["### Tests", "- x (#1)"], "outside"),
        (["### Migration notes", "- x (#1)"], "outside"),
        (["### Added", "- x (#1)", "### Added", "- y (#2)"], "twice"),
        (["### Fixed", "- x (#1)", "### Added", "- y (#2)"], "order"),
        (["- x (#1)"], "no ###"),
    ]
    bad = []
    for lines, want in cases:
        got = category_problems(lines)
        if (want is None) != (got is None) or (want and want not in got):
            bad.append("%s -> %r" % (lines, got))
    return not bad, "; ".join(bad)


def t_self_private_patterns():
    dirty = ["see /home/someone/ws", "path `~/ws/x`", "mail a.b@example.com", "C:\\Users\\x", "/root/.cache"]
    clean = ["author 1+x@users.noreply.github.com", "image ghcr.io/ycpss91255-lab/frame_source:0.1.0-rc1",
             "uses: org/repo/.github/workflows/x.yaml@v0.43.0-rc9", "range a~b", "#24 home"]
    bad = [d for d in dirty if not private_hits(d)] + ["clean flagged: " + c for c in clean if private_hits(c)]
    return not bad, "; ".join(bad)


def t_self_entry_shape():
    lines = ["### Added", "- **a** (#1) -- x", "  continued", "  - sub item", "", "* star (#2)", "+ plus (#3)",
             "  - stray indented (#4)", "```", "* fenced is fine", "```"]
    got = bad_bullets(lines)
    want = ["* star (#2)", "+ plus (#3)", "  - stray indented (#4)"]
    entries = entries_in(["### Added", "- **a** (#1)", "  b   c", "- d (#2)", "### Fixed", "- e (#3)"])
    ok = got == want and entries == ["- **a** (#1) b c", "- d (#2)", "- e (#3)"]
    return ok, "bad_bullets=%r entries=%r" % (got, entries)


def t_self_tag_shape():
    good = ["v0.1.0", "v0.1.0-rc1", "v1.20.3-rc12"]
    badv = ["0.1.0", "v0.1", "v0.1.0-rc0", "v0.1.0-beta1", "v0.1.0-rc.1"]
    bad = [g for g in good if not TAG_RE.match(g)] + [b for b in badv if TAG_RE.match(b)]
    ok = not bad and core_version("v0.1.0-rc1") == "0.1.0"
    return ok, "tag regex wrong for: %s" % bad


CHECKS = [
    ("self-test: category roster check refuses unknown, repeated and out-of-order headings", t_self_category_roster),
    ("self-test: private-data patterns catch home paths and emails, pass noreply and image refs", t_self_private_patterns),
    ("self-test: entries are '- ' at column 0 with continuations; '*', '+', stray indents refused", t_self_entry_shape),
    ("self-test: tag shape is vX.Y.Z or vX.Y.Z-rcN and X.Y.Z strips the rc", t_self_tag_shape),
    ("doc/changelog/CHANGELOG.md and doc/changelog/v0.1.md exist", t_files_exist),
    ("index links every series file and no missing one", t_index_links_every_series),
    ("index carries a v0.1 row", t_index_names_v01),
    ("index block is exactly what base's changelog_index.sh renders, between its markers", t_index_is_generated_block),
    ("v0.1.md has a title and links back to the index", t_series_points_at_index),
    ("every version heading is a vX.Y.Z(-rcN) tag of its own series file", t_series_files_hold_only_their_series),
    ("v0.1.md has an [Unreleased] section", t_unreleased_heading),
    ("v0.1.md has exactly one '## [" + RELEASE + "] - YYYY-MM-DD' heading", t_release_heading),
    ("[" + RELEASE + "] uses only the locked categories, each once, in roster order", t_release_categories),
    ("[" + RELEASE + "] entries: '- ' at column 0, <= 700 chars, cite #N, no repeats", t_release_entries),
    ("[" + RELEASE + "] summarises frame_source's first features", t_release_covers_features),
    ("[" + RELEASE + "] has a link definition to its release", t_release_link),
    ("every version heading has a link definition to this repo", t_every_heading_has_link),
    ("changelog files carry no home path or personal email", t_no_private_data),
    ("Cargo versions equal X.Y.Z of the newest changelog tag", t_cargo_versions_match_tag),
    ("package.xml versions equal X.Y.Z of the newest changelog tag", t_package_xml_versions_match_tag),
    ("every module Cargo.toml / package.xml is under the version check", t_every_manifest_is_listed),
]

if __name__ == "__main__":
    for desc, fn in CHECKS:
        check(desc, fn)
    failed = results.count(False)
    print("%d checks, %d failed" % (len(results), failed))
    sys.exit(1 if failed else 0)
