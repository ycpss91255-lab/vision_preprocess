#!/usr/bin/env python3
"""Checks that the CI workflow provides the required `gate` check.

Expected in .github/workflows/ci.yaml:
- a job with id `gate` (name `gate`) running on an ubuntu runner;
- triggers: pull_request, merge_group, and push to main;
- steps in the gate job that run `just test` and `just lint` in
  modules/frame_source (via working-directory or `cd`), and run this test.

Run from the repo root (in the container: /work). Prints every failed check
and exits non-zero if any failed.
"""

import re
import sys
from pathlib import Path

import yaml

WORKFLOW = Path(".github/workflows/ci.yaml")
MODULE_DIR = "modules/frame_source"
SELF = "tests/ci_gate_test.py"


def norm_dir(path):
    """'./modules/frame_source/' -> 'modules/frame_source'."""
    path = str(path).strip()
    while path.startswith("./"):
        path = path[2:]
    return path.rstrip("/")


def triggers_of(workflow):
    """The `on:` section as a dict; PyYAML parses a bare `on` key as True."""
    on = workflow.get("on", workflow.get(True))
    if on is None:
        return {}
    if isinstance(on, str):
        return {on: None}
    if isinstance(on, list):
        return {name: None for name in on}
    if isinstance(on, dict):
        return on
    return {}


def runs_just(run, recipe):
    """True if a shell script invokes `just <recipe>` (not e.g. `just test-ci`)."""
    return re.search(rf"(^|[\s;&|])just\s+{re.escape(recipe)}(?![\w-])", run) is not None


def step_runs_in_module(step, job_default_dir):
    run = step.get("run") or ""
    workdir = step.get("working-directory", job_default_dir)
    if workdir is not None and norm_dir(workdir) == MODULE_DIR:
        return True
    return re.search(rf"\bcd\s+(\./)?{re.escape(MODULE_DIR)}/?(\s|$|;|&)", run) is not None


def check(workflow):
    failures = []
    if not isinstance(workflow, dict):
        return [f"{WORKFLOW}: top level is not a mapping"]

    triggers = triggers_of(workflow)
    for event in ("pull_request", "merge_group", "push"):
        if event not in triggers:
            failures.append(f"trigger `{event}` missing from `on:` (found: {sorted(map(str, triggers))})")
    if "push" in triggers:
        push = triggers["push"] or {}
        branches = push.get("branches") if isinstance(push, dict) else None
        if not branches or "main" not in branches:
            failures.append(f"`on.push.branches` must include main (found: {branches})")

    jobs = workflow.get("jobs") or {}
    gate = jobs.get("gate") if isinstance(jobs, dict) else None
    if not isinstance(gate, dict):
        failures.append(f"job id `gate` missing (jobs: {sorted(jobs) if isinstance(jobs, dict) else jobs})")
        return failures

    if gate.get("name") != "gate":
        failures.append(f"job `gate` must have name `gate` (found: {gate.get('name')!r})")

    runs_on = gate.get("runs-on")
    labels = runs_on if isinstance(runs_on, list) else [runs_on]
    if not any(isinstance(label, str) and label.startswith("ubuntu") for label in labels):
        failures.append(f"job `gate` must run on ubuntu (runs-on: {runs_on!r})")

    default_dir = ((gate.get("defaults") or {}).get("run") or {}).get("working-directory")
    steps = [s for s in (gate.get("steps") or []) if isinstance(s, dict)]
    for recipe in ("test", "lint"):
        if not any(
            runs_just(s.get("run") or "", recipe) and step_runs_in_module(s, default_dir)
            for s in steps
        ):
            failures.append(
                f"job `gate` has no step running `just {recipe}` in {MODULE_DIR} "
                "(use working-directory or `cd`)"
            )
    if not any(SELF in (s.get("run") or "") or runs_just(s.get("run") or "", "test-ci") for s in steps):
        failures.append(f"job `gate` has no step running {SELF} (or `just test-ci`)")

    return failures


def main():
    if not WORKFLOW.is_file():
        print(f"FAIL: workflow file {WORKFLOW} does not exist", file=sys.stderr)
        return 1
    try:
        workflow = yaml.safe_load(WORKFLOW.read_text())
    except yaml.YAMLError as err:
        print(f"FAIL: {WORKFLOW} is not valid YAML: {err}", file=sys.stderr)
        return 1

    failures = check(workflow)
    for failure in failures:
        print(f"FAIL: {failure}", file=sys.stderr)
    if failures:
        print(f"{len(failures)} check(s) failed", file=sys.stderr)
        return 1
    print(f"OK: {WORKFLOW} provides the `gate` check")
    return 0


if __name__ == "__main__":
    sys.exit(main())
