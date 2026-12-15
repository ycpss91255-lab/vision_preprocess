import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile

import tomli
import yaml

BASE_VERSION = "v0.43.0-rc9"
WORKER = "ycpss91255-lab/base/.github/workflows/build-worker.yaml@" + BASE_VERSION
PUBLISHER = "ycpss91255-lab/base/.github/workflows/publish-worker.yaml@" + BASE_VERSION
VENDORED_PUBLISHER = ".base/.github/workflows/publish-worker.yaml"
RUST_BASE = "ghcr.io/ycpss91255-lab/ros_node-rs:main-rust-base"
MAIN = ".github/workflows/main.yaml"
OLD_WORKFLOW = ".github/workflows/ci.yaml"
IMAGE_RULES = ["@basename", "prefix:docker_", "suffix:_ws"]
MODULES = ["frame_source"]

results = []


def check(desc, fn):
    try:
        ok, why = fn()
    except Exception as e:
        ok, why = False, "%s: %s" % (type(e).__name__, e)
    results.append(ok)
    print("%s  %s%s" % ("PASS" if ok else "FAIL", desc, "" if ok or not why else "\n      " + why))


def load_main():
    with open(MAIN, encoding="utf-8") as f:
        wf = yaml.safe_load(f)
    if not isinstance(wf, dict):
        raise ValueError("%s is not a mapping" % MAIN)
    return wf


def triggers(wf):
    on = wf.get("on", wf.get(True))
    if isinstance(on, str):
        return {on: None}
    if isinstance(on, list):
        return {k: None for k in on}
    return on or {}


def jobs(wf):
    return wf.get("jobs") or {}


def modules():
    return sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob("modules/*/Dockerfile"))


def build_jobs(wf):
    return {k: j for k, j in jobs(wf).items() if isinstance(j, dict) and j.get("uses") == WORKER}


def gate_job(wf):
    found = [j for k, j in jobs(wf).items() if isinstance(j, dict) and (j.get("name") or k) == "gate"]
    return found[0] if len(found) == 1 else None


def needs(job):
    n = job.get("needs") or []
    return [n] if isinstance(n, str) else list(n)


def matrix_var(expr):
    m = re.search(r"\$\{\{\s*matrix\.([A-Za-z_][A-Za-z0-9_-]*)\s*\}\}", str(expr))
    return m.group(1) if m else None


def t_main_exists():
    wf = load_main()
    return bool(jobs(wf)), "no jobs"


def t_triggers():
    on = triggers(load_main())
    push = on.get("push") or {}
    branches = push.get("branches") or [] if isinstance(push, dict) else []
    missing = [e for e in ("pull_request", "merge_group", "push") if e not in on]
    if missing:
        return False, "missing triggers: %s" % missing
    return "main" in branches, "push.branches %s lacks main" % branches


def t_old_workflow_gone():
    return not os.path.exists(OLD_WORKFLOW), "%s still exists" % OLD_WORKFLOW


def t_modules_present():
    missing = [m for m in MODULES if m not in modules()]
    return not missing, "modules without a Dockerfile: %s (have %s)" % (missing, modules())


def t_merge_group_trust():
    j = jobs(load_main()).get("merge-group-trust")
    if not isinstance(j, dict):
        return False, "no job merge-group-trust"
    return "same_repo" in (j.get("outputs") or {}), "merge-group-trust has no outputs.same_repo"


def t_build_job_worker():
    b = build_jobs(load_main())
    return len(b) == 1, "jobs calling %s: %s (want exactly 1)" % (WORKER, sorted(b))


def the_build_job():
    b = build_jobs(load_main())
    if len(b) != 1:
        raise ValueError("want exactly one job calling %s, got %s" % (WORKER, sorted(b)))
    return next(iter(b.items()))


def t_build_matrix_is_modules():
    _, j = the_build_job()
    matrix = (j.get("strategy") or {}).get("matrix")
    if matrix is None:
        return False, "the build job has no strategy.matrix"
    var = matrix_var((j.get("with") or {}).get("context_path", ""))
    if var is None:
        return False, "with.context_path does not use a matrix value"
    if isinstance(matrix, str):
        m = re.search(r"needs\.([A-Za-z0-9_-]+)\.outputs", matrix)
        if not m:
            return False, "matrix %r is neither a list nor needs.<job>.outputs" % matrix
        return m.group(1) in needs(j), "matrix job %s is not in needs" % m.group(1)
    values = matrix.get(var)
    if not isinstance(values, list):
        return False, "matrix.%s is not a list: %r" % (var, values)
    return sorted(values) == modules(), "matrix.%s %s != modules with a Dockerfile %s" % (
        var, sorted(values), modules())


def t_build_inputs():
    _, j = the_build_job()
    w = j.get("with") or {}
    ctx, name = str(w.get("context_path", "")), str(w.get("image_name", ""))
    var = matrix_var(ctx)
    errs = []
    if not (var and re.fullmatch(r"modules/\$\{\{\s*matrix\.%s\s*\}\}/?" % re.escape(var), ctx)):
        errs.append("context_path %r is not modules/${{ matrix.<module> }}" % ctx)
    if matrix_var(name) != var:
        errs.append("image_name %r is not the same matrix value as context_path" % name)
    df = str(w.get("dockerfile_path", ""))
    if df and df.rstrip("/") not in (ctx.rstrip("/") + "/Dockerfile",):
        errs.append("dockerfile_path %r is not <context_path>/Dockerfile" % df)
    plats = sorted(p.strip() for p in str(w.get("platforms", "")).split(","))
    if plats != ["linux/amd64", "linux/arm64"]:
        errs.append("platforms %r" % w.get("platforms"))
    if "merge-group-trust" not in needs(j) or "needs.merge-group-trust.outputs.same_repo" not in str(
            w.get("merge_group_same_repo", "")):
        errs.append("merge_group_same_repo does not come from merge-group-trust")
    return not errs, "; ".join(errs)


def t_gate_job():
    wf = load_main()
    g = gate_job(wf)
    if g is None:
        return False, "no single job whose check name is exactly 'gate'"
    errs = []
    if "uses" in g:
        errs.append("gate calls a reusable workflow (check would be 'gate / ...')")
    if "strategy" in g:
        errs.append("gate has a strategy (matrix check names are 'gate (...)')")
    cond = re.sub(r"\s+", "", str(g.get("if", "")))
    m = re.fullmatch(r"\$\{\{(.*)\}\}", cond)
    if m:
        cond = m.group(1)
    if cond != "always()":
        errs.append("gate's `if` is %r, not exactly always()" % g.get("if"))
    bname, _ = the_build_job()
    if bname not in needs(g):
        errs.append("gate does not need %s" % bname)
    return not errs, "; ".join(errs)


def t_gate_steps():
    g = gate_job(load_main())
    if g is None:
        return False, "no gate job"
    runs = "\n".join(str(s.get("run", "")) for s in g.get("steps") or [])
    errs = []
    if "needs.*.result" not in yaml.safe_dump(g):
        errs.append("gate does not check needs.*.result")
    if not re.search(r"(^|\s)just test(\s|$)", runs):
        errs.append("gate does not run `just test`")
    if not re.search(r"(^|\s)just lint(\s|$)", runs):
        errs.append("gate does not run `just lint`")
    return not errs, "; ".join(errs)


def publish_jobs(wf):
    return {k: j for k, j in jobs(wf).items() if isinstance(j, dict) and j.get("uses") == PUBLISHER}


def the_publish_job():
    p = publish_jobs(load_main())
    if len(p) != 1:
        raise ValueError("want exactly one job calling %s, got %s" % (PUBLISHER, sorted(p)))
    return next(iter(p.items()))


def condition(expr):
    cond = re.sub(r"\s+", "", str(expr or ""))
    m = re.fullmatch(r"\$\{\{(.*)\}\}", cond)
    return (m.group(1) if m else cond).replace('"', "'")


def t_tag_trigger():
    push = triggers(load_main()).get("push") or {}
    tags = push.get("tags") or [] if isinstance(push, dict) else []
    if isinstance(tags, str):
        tags = [tags]
    return "v*" in tags, "push.tags %s lacks v*" % tags


def t_publish_job_worker():
    p = publish_jobs(load_main())
    return len(p) == 1, "jobs calling %s: %s (want exactly 1)" % (PUBLISHER, sorted(p))


def t_publish_only_on_tags():
    _, j = the_publish_job()
    cond = condition(j.get("if"))
    errs = []
    terms = cond.split("&&")
    if not any(re.fullmatch(r"startsWith\(github\.ref,'refs/tags/v?'\)", t) for t in terms):
        errs.append("if %r does not require startsWith(github.ref, 'refs/tags/v')" % j.get("if"))
    if "||" in cond:
        errs.append("if %r has an || branch that can run off a tag" % j.get("if"))
    if "refs/heads" in cond:
        errs.append("if %r names a branch" % j.get("if"))
    return not errs, "; ".join(errs)


def t_publish_needs_build():
    _, j = the_publish_job()
    bname, _ = the_build_job()
    return bname in needs(j), "publish job needs %s, not %s" % (needs(j), bname)


def t_publish_inputs():
    _, j = the_publish_job()
    _, b = the_build_job()
    w = j.get("with") or {}
    errs = []
    matrix = (j.get("strategy") or {}).get("matrix")
    name = str(w.get("image_name", ""))
    var = matrix_var(name)
    if not isinstance(matrix, dict) or var is None:
        errs.append("image_name %r is not a value of the job's own strategy.matrix" % name)
    else:
        if not re.fullmatch(r"\$\{\{\s*matrix\.%s\s*\}\}" % re.escape(var), name):
            errs.append("image_name %r is not exactly ${{ matrix.%s }}" % (name, var))
        values = matrix.get(var)
        if not isinstance(values, list) or sorted(values) != modules():
            errs.append("matrix.%s %r != modules with a Dockerfile %s" % (var, values, modules()))
        ctx = str(w.get("context_path", ""))
        if not re.fullmatch(r"modules/\$\{\{\s*matrix\.%s\s*\}\}/?" % re.escape(var), ctx):
            errs.append("context_path %r is not modules/${{ matrix.%s }}" % (ctx, var))
    if w.get("target") != "runtime":
        errs.append("target %r, want runtime" % w.get("target"))
    if str(w.get("tag_suffix", "")) != "":
        errs.append("tag_suffix %r: the tag must be the bare version" % w.get("tag_suffix"))
    if str(w.get("registry", "ghcr.io")) != "ghcr.io":
        errs.append("registry %r, want ghcr.io" % w.get("registry"))
    plats = sorted(p.strip() for p in str(w.get("platforms", "")).split(","))
    if plats != ["linux/amd64", "linux/arm64"]:
        errs.append("platforms %r" % w.get("platforms"))
    bctx = str((b.get("with") or {}).get("build_contexts", "")).split()
    if sorted(str(w.get("build_contexts", "")).split()) != sorted(bctx):
        errs.append("build_contexts %r differ from the build job's %r" % (w.get("build_contexts"), bctx))
    return not errs, "; ".join(errs)


def t_publish_not_latest_on_prerelease():
    _, j = the_publish_job()
    latest = (j.get("with") or {}).get("is_latest", False)
    if latest is False:
        return True, ""
    if latest is not True:
        return False, "is_latest %r is neither false nor true" % latest
    with open(VENDORED_PUBLISHER, encoding="utf-8") as f:
        text = f.read()
    return "release-ref.sh prerelease" in text, "is_latest true but %s has no prerelease guard" % VENDORED_PUBLISHER


def granted(perms, scope):
    if perms == "write-all":
        return True
    return isinstance(perms, dict) and perms.get(scope) == "write"


def t_packages_write_only_on_publish():
    wf = load_main()
    pname, p = the_publish_job()
    errs = []
    if granted(wf.get("permissions"), "packages") or "permissions" not in wf:
        errs.append("workflow-level permissions grant packages: write (or are unset)")
    if not granted(p.get("permissions"), "packages"):
        errs.append("publish job %s lacks packages: write" % pname)
    for k, j in jobs(wf).items():
        if k != pname and isinstance(j, dict) and granted(j.get("permissions"), "packages"):
            errs.append("job %s also grants packages: write" % k)
    return not errs, "; ".join(errs)


def t_gate_not_on_publish():
    g = gate_job(load_main())
    if g is None:
        return False, "no gate job"
    pname, _ = the_publish_job()
    return pname not in needs(g), "gate needs %s, which is skipped off a tag" % pname


def t_base_version():
    with open(".base/.version", encoding="utf-8") as f:
        v = f.read().strip()
    return v == BASE_VERSION, ".base/.version is %r" % v


def t_base_subtree_tools():
    need = [".base/dist/script/base/just-version.sh", ".base/script/ci/install-just.sh"]
    missing = [p for p in need if not os.path.isfile(p)]
    return not missing, "missing %s" % missing


def t_setup_toml_image_rule():
    with open("setup.toml", encoding="utf-8") as f:
        text = f.read()
    rules = re.findall(r'^\s*rule\s*=\s*"([^"]*)"', text, re.M)
    if not rules:
        return False, "no [[image.rules]] rule"
    if rules[0] != "@basename":
        return False, "first image rule %r is not @basename" % rules[0]
    fixed = [r for r in rules if r.startswith("string:")]
    if fixed:
        return False, "fixed string: rules %r" % fixed
    return rules == IMAGE_RULES, "image rules %r, want %r" % (rules, IMAGE_RULES)


def toml_section(text, name):
    out = {}
    cur = None
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("["):
            cur = line
            continue
        if cur == name and "=" in line:
            k, v = line.split("=", 1)
            out[k.strip().strip('"')] = v.strip().strip('"')
    return out


def t_setup_toml_test_ipc():
    with open("setup.toml", encoding="utf-8") as f:
        text = f.read()
    stage = toml_section(text, '["stage:devel-test"]')
    if not stage:
        return False, 'setup.toml has no ["stage:devel-test"] section'
    ipc = stage.get("network.ipc")
    return ipc in ("private", "shareable"), '["stage:devel-test"] "network.ipc" is %r, want private' % ipc


def t_root_justfile():
    with open("justfile", encoding="utf-8") as f:
        text = f.read()
    missing = [r for r in ("test", "lint") if not re.search(r"^%s\s*:" % r, text, re.M)]
    return not missing, "root justfile lacks recipes %s" % missing


PROBE_MODULE = "zz_ci_probe_module"

STUB = """#!/bin/sh
# Stub: log the call (cwd, then each argument on its own line), succeed.
{ echo "CALL $(pwd)"; for a in "$@"; do echo "ARG $a"; done; echo END; } >> "$CALL_LOG"
"""


def recipe_body(text, recipe):
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if re.match(r"^@?%s(\s+[^:=]*)?:(?!=)" % re.escape(recipe), line):
            body = []
            for l in lines[i + 1:]:
                if l.strip() == "":
                    if body and body[-1].endswith("\\"):
                        continue
                    break
                if not l[:1].isspace():
                    break
                body.append(l.strip())
            joined, cur = [], ""
            for l in body:
                if l.startswith("#") and not cur and not l.startswith("#!"):
                    continue
                cur += l[:-1] + " " if l.endswith("\\") else l
                if not l.endswith("\\"):
                    joined.append(cur)
                    cur = ""
            return joined
    return None


def calls_module(log_text, tmp, module, recipe):
    mdir = os.path.join(tmp, "modules", module)
    for block in log_text.split("END\n"):
        lines = block.splitlines()
        if not lines or not lines[0].startswith("CALL "):
            continue
        cwd = os.path.normpath(lines[0][5:])
        args = [l[4:] for l in lines[1:] if l.startswith("ARG ")]
        if recipe not in args:
            continue
        jf = None
        for i, a in enumerate(args):
            if a in ("-f", "--justfile") and i + 1 < len(args):
                jf = args[i + 1]
            elif a.startswith("--justfile="):
                jf = a.split("=", 1)[1]
            elif a in ("-d", "--working-directory") and i + 1 < len(args) and jf is None:
                jf = os.path.join(args[i + 1], "justfile")
        if jf is None:
            jf = os.path.join(cwd, "justfile")
        if os.path.normpath(os.path.join(cwd, jf)) == os.path.join(mdir, "justfile"):
            return True
    return False


def run_recipe(recipe):
    with open("justfile", encoding="utf-8") as f:
        text = f.read()
    body = recipe_body(text, recipe)
    if not body:
        return None, "no recipe %s in the root justfile" % recipe
    variables = dict(re.findall(r'^([A-Za-z_][A-Za-z0-9_-]*)\s*:=\s*"([^"]*)"', text, re.M))
    real = sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob("modules/*/justfile"))
    if not real:
        return None, "no modules/*/justfile"
    tmp = tempfile.mkdtemp(prefix="ci_justfile_probe_")
    try:
        tmp = os.path.realpath(tmp)
        for m in real + [PROBE_MODULE]:
            os.makedirs(os.path.join(tmp, "modules", m))
            with open(os.path.join(tmp, "modules", m, "justfile"), "w") as f:
                f.write("test:\n    true\nlint:\n    true\n")
        shutil.copy("justfile", os.path.join(tmp, "justfile"))
        bindir = os.path.join(tmp, ".stubbin")
        os.makedirs(bindir)
        for tool in ("just", "docker"):
            path = os.path.join(bindir, tool)
            with open(path, "w") as f:
                f.write(STUB)
            os.chmod(path, 0o755)
        log = os.path.join(tmp, ".calls.log")
        open(log, "w").close()
        env = dict(os.environ, PATH=bindir + os.pathsep + os.environ.get("PATH", ""), CALL_LOG=log)
        variables["root"] = tmp

        def interp(line):
            def one(m):
                expr = m.group(1).strip()
                if expr == "justfile_directory()":
                    return tmp
                return variables.get(expr, m.group(0))
            return re.sub(r"\{\{(.*?)\}\}", one, line)

        if body[0].startswith("#!"):
            script = os.path.join(tmp, ".recipe")
            with open(script, "w") as f:
                f.write("\n".join(interp(l) for l in body) + "\n")
            os.chmod(script, 0o755)
            cmds = [[script]]
        else:
            cmds = [["sh", "-cu", interp(l.lstrip("@-"))] for l in body]
        for cmd in cmds:
            r = subprocess.run(cmd, cwd=tmp, env=env, capture_output=True, text=True)
            if r.returncode != 0:
                return None, "recipe %s line failed under stubs: %s %s" % (recipe, cmd[-1], r.stderr.strip())
        with open(log) as f:
            calls = f.read()
        missed = [m for m in real + [PROBE_MODULE] if not calls_module(calls, tmp, m, recipe)]
        return missed, ""
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def t_root_recipes_cover_modules():
    errs = []
    for recipe in ("test", "lint"):
        missed, why = run_recipe(recipe)
        if missed is None:
            errs.append(why)
        elif missed:
            errs.append("root `just %s` does not run `%s` of modules %s (%s is a probe added for this "
                        "check: list modules/* instead of naming them)" % (recipe, recipe, missed, PROBE_MODULE))
    return not errs, "; ".join(errs)


def recipe_closure(text, recipe, seen=None):
    seen = set() if seen is None else seen
    if recipe in seen:
        return []
    seen.add(recipe)
    head = re.search(r"^@?%s(\s+[^:=]*)?:(?!=)(.*)$" % re.escape(recipe), text, re.M)
    if not head:
        return []
    lines = list(recipe_body(text, recipe) or [])
    out = list(lines)
    for dep in re.findall(r"[A-Za-z_][A-Za-z0-9_-]*", head.group(2)):
        out += recipe_closure(text, dep, seen)
    for l in lines:
        m = re.search(r"\bjust\s+-f\s+\"?\{\{\s*root\s*\}\}/justfile\"?\s+([A-Za-z_][A-Za-z0-9_-]*)", l)
        if m:
            out += recipe_closure(text, m.group(1), seen)
    return out


def runs_in_docker(recipe, script):
    with open("justfile", encoding="utf-8") as f:
        text = f.read()
    lines = recipe_closure(text, recipe)
    hits = [l for l in lines if script in l]
    if not hits:
        return False, "root `just %s` never runs %s" % (recipe, script)
    if not any("docker run" in l for l in hits):
        return False, "root `just %s` runs %s outside docker: %s" % (recipe, script, hits)
    return True, ""


def t_lint_runs_comment_check():
    return runs_in_docker("lint", "tests/ci/comment_check.py")


def t_test_runs_comment_check_selftest():
    return runs_in_docker("test", "tests/ci/comment_check_test.py")


def stages(text):
    args = {}
    out = []
    seen_from = False
    for line in text.splitlines():
        s = line.strip()
        m = re.match(r"ARG\s+([A-Za-z_][A-Za-z0-9_]*)(?:=(.*))?$", s, re.I)
        if m and not seen_from:
            args[m.group(1)] = (m.group(2) or "").strip().strip('"')
        m = re.match(r"FROM\s+(?:--\S+\s+)*(\S+)(?:\s+AS\s+(\S+))?", s, re.I)
        if m:
            seen_from = True
            base = re.sub(r"\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?",
                          lambda v: args.get(v.group(1), v.group(0)), m.group(1))
            out.append((base, (m.group(2) or "").lower()))
    return out


def module_dockerfiles():
    files = sorted(glob.glob("modules/*/Dockerfile"))
    if not files:
        raise ValueError("no modules/*/Dockerfile")
    return files


def t_stages():
    errs = []
    for f in module_dockerfiles():
        with open(f, encoding="utf-8") as fh:
            text = fh.read()
        st = stages(text)
        names = {n: b for b, n in st if n}
        for need in ("devel", "devel-test"):
            if need not in names:
                errs.append("%s: no stage %s" % (f, need))
        if names.get("devel-test") not in (None, "devel"):
            errs.append("%s: devel-test is FROM %s, not devel" % (f, names["devel-test"]))
        if ("runtime" in names) != ("runtime-test" in names):
            errs.append("%s: runtime and runtime-test must come together" % f)
        if not re.search(r"^\s*ARG\s+TEST_TOOLS_IMAGE\b", text, re.M | re.I) or \
                not re.search(r"FROM\s+\$\{?TEST_TOOLS_IMAGE\}?", text, re.I):
            errs.append("%s: no ARG TEST_TOOLS_IMAGE / FROM ${TEST_TOOLS_IMAGE}" % f)
    return not errs, "; ".join(errs)


def t_rust_base():
    errs = []
    for f in module_dockerfiles():
        with open(f, encoding="utf-8") as fh:
            bases = [b for b, _ in stages(fh.read())]
        if RUST_BASE not in bases:
            errs.append("%s: no stage built on %s (bases %s)" % (f, RUST_BASE, bases))
    return not errs, "; ".join(errs)


def t_copy_sources_in_context():
    errs = []
    for f in module_dockerfiles():
        ctx = os.path.dirname(f)
        with open(f, encoding="utf-8") as fh:
            text = re.sub(r"\\\n", " ", fh.read())
        for line in text.splitlines():
            m = re.match(r"\s*(COPY|ADD)\s+(.*)$", line, re.I)
            if not m:
                continue
            words = m.group(2).split()
            if any(w.startswith("--from") for w in words):
                continue
            srcs = [w.strip('"') for w in words if not w.startswith("--")][:-1]
            for src in srcs:
                if "$" in src:
                    continue
                if not glob.glob(os.path.join(ctx, src)):
                    errs.append("%s: COPY source %s not in context %s" % (f, src, ctx))
    return not errs, "; ".join(errs)


def stage_body(text, name):
    text = re.sub(r"\\\n", " ", text)
    out, cur = [], None
    for line in text.splitlines():
        m = re.match(r"\s*FROM\s+(?:--\S+\s+)*\S+(?:\s+AS\s+(\S+))?", line, re.I)
        if m:
            cur = (m.group(1) or "").lower()
            continue
        if cur == name:
            out.append(line)
    return "\n".join(out)


def check_runtime_image(args):
    base = args.get("BASE_IMAGE", RUST_BASE)
    if base == RUST_BASE:
        distro = os.environ["ROS_DISTRO"]
    else:
        match = re.fullmatch(r"ros:([a-z]+)-.+", base)
        if not match:
            return False, "cannot determine ROS distro of BASE_IMAGE=%s" % base
        distro = match.group(1)
    expected = "ros:%s-ros-core" % distro
    actual = args.get("RUNTIME_IMAGE")
    return actual == expected, "BASE_IMAGE=%s, RUNTIME_IMAGE=%r, want %s" % (base, actual, expected)


def t_setup_runtime_image():
    with open("setup.toml", "rb") as f:
        args = tomli.load(f)["build"]["args"]
    return check_runtime_image({arg["key"]: arg["value"] for arg in args})


def t_build_runtime_image():
    _, job = the_build_job()
    lines = job["with"].get("build_args", "").splitlines()
    return check_runtime_image(dict(line.strip().split("=", 1) for line in lines if "=" in line))


def t_dockerfile_runtime_image():
    for path in module_dockerfiles():
        with open(path, encoding="utf-8") as f:
            text = f.read()
        if not re.search(r"^\s*FROM\s+\$\{RUNTIME_IMAGE\}\s+AS\s+runtime\s*$", text, re.M | re.I):
            return False, "%s: expected FROM ${RUNTIME_IMAGE} AS runtime" % path
        images = {name: base for base, name in stages(text)}
        ok, why = check_runtime_image({"BASE_IMAGE": images["devel"], "RUNTIME_IMAGE": images["runtime"]})
        if not ok:
            return False, "%s: %s" % (path, why)
    return True, ""


def t_runtime_stages():
    errs = []
    for f in module_dockerfiles():
        with open(f, encoding="utf-8") as fh:
            text = fh.read()
        names = {n: b for b, n in stages(text) if n}
        missing = [s for s in ("runtime", "runtime-test") if s not in names]
        if missing:
            errs.append("%s: no stage %s" % (f, missing))
            continue
        if names["runtime-test"] != "runtime":
            errs.append("%s: runtime-test is FROM %s, not runtime" % (f, names["runtime-test"]))
        cur, seen = "runtime", set()
        while cur in names and cur not in seen:
            seen.add(cur)
            base = names[cur]
            if base == RUST_BASE or base in ("devel", "devel-test"):
                errs.append("%s: runtime is built on %s (carries the Rust toolchain)" % (f, base))
                break
            cur = base
        body = stage_body(text, "runtime-test")
        if not re.search(r"^\s*COPY\b.*\btest/bats/runtime\b", body, re.M | re.I):
            errs.append("%s: runtime-test does not COPY test/bats/runtime" % f)
        if not re.search(r"^\s*RUN\b.*\bbats\b", body, re.M | re.I):
            errs.append("%s: runtime-test has no RUN that runs bats" % f)
    _, j = the_build_job()
    if str((j.get("with") or {}).get("build_runtime", True)).lower() == "false":
        errs.append("the build job sets build_runtime: false")
    return not errs, "; ".join(errs)


CHECKS = [
    ("main.yaml exists and has jobs", t_main_exists),
    ("main.yaml triggers: push (main), pull_request, merge_group", t_triggers),
    ("the old ci.yaml is gone", t_old_workflow_gone),
    ("modules/frame_source has a Dockerfile (a build matrix entry)", t_modules_present),
    ("job merge-group-trust with outputs.same_repo", t_merge_group_trust),
    ("exactly one job calls build-worker@" + BASE_VERSION, t_build_job_worker),
    ("the build job's matrix is the modules (modules/*/Dockerfile)", t_build_matrix_is_modules),
    ("build inputs: context_path/image_name from the matrix, amd64+arm64, merge_group_same_repo",
     t_build_inputs),
    ("a job named exactly gate: no uses, no matrix, if exactly always(), needs the build", t_gate_job),
    ("gate checks needs.*.result and runs just test and just lint", t_gate_steps),
    ("main.yaml triggers on push of v* tags", t_tag_trigger),
    ("exactly one job calls publish-worker@" + BASE_VERSION, t_publish_job_worker),
    ("the publish job runs only on a refs/tags/v* ref", t_publish_only_on_tags),
    ("the publish job needs the build job", t_publish_needs_build),
    ("publish inputs: image_name/context_path from a modules matrix, target runtime, bare version tag, "
     "ghcr.io, amd64+arm64, build_contexts as build", t_publish_inputs),
    ("the publish job never marks a prerelease tag latest", t_publish_not_latest_on_prerelease),
    ("packages: write only on the publish job", t_packages_write_only_on_publish),
    ("gate does not need the tag-only publish job", t_gate_not_on_publish),
    (".base/.version is " + BASE_VERSION, t_base_version),
    (".base carries the just pin and installer the gate uses", t_base_subtree_tools),
    ("setup.toml image rules: @basename first, no string:, template order", t_setup_toml_image_rule),
    ("setup.toml: the test service (stage devel-test) uses private IPC, not the host /dev/shm", t_setup_toml_test_ipc),
    ("root justfile has test and lint", t_root_justfile),
    ("root just test / lint run every modules/*/justfile (probe module added)", t_root_recipes_cover_modules),
    ("root just lint runs tests/ci/comment_check.py in docker", t_lint_runs_comment_check),
    ("root just test runs tests/ci/comment_check_test.py in docker", t_test_runs_comment_check_selftest),
    ("module Dockerfiles: devel, devel-test FROM devel, test-tools, runtime pair", t_stages),
    ("module Dockerfiles build on " + RUST_BASE, t_rust_base),
    ("Dockerfile: runtime uses RUNTIME_IMAGE with a matching ros-core default", t_dockerfile_runtime_image),
    ("setup.toml: RUNTIME_IMAGE matches the ROS distro of BASE_IMAGE", t_setup_runtime_image),
    ("build-worker: RUNTIME_IMAGE matches the ROS distro of BASE_IMAGE", t_build_runtime_image),
    ("module Dockerfiles: COPY sources exist in the module build context", t_copy_sources_in_context),
    ("module Dockerfiles: runtime off the Rust toolchain, runtime-test FROM runtime runs the bats smoke; "
     "build_runtime not off", t_runtime_stages),
]

if __name__ == "__main__":
    for desc, fn in CHECKS:
        check(desc, fn)
    failed = results.count(False)
    print("%d checks, %d failed" % (len(results), failed))
    sys.exit(1 if failed else 0)
