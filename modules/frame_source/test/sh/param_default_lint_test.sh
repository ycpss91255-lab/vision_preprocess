#!/bin/sh
# Tests for script/lint/param_no_default.sh (ros_node-rs#2):
# "程式內沒有以預設值宣告參數" — parameter defaults live only in
# config/<node>.param.yaml, never in code.
#
# Run: docker run --rm -v "$PWD":/w -w /w alpine:3.20 sh test/sh/param_default_lint_test.sh
# POSIX sh + busybox grep only.
#
# Lint interface under test (set by repo lead):
#   sh script/lint/param_no_default.sh <dir>...
#   - scans *.rs files under each <dir> (other files are ignored)
#   - violation: prints "<file>:<line>: <reason>" per violation, exit 1
#   - clean: exit 0
#   - nonexistent path: exit 2
#
# What counts as "declaring a parameter with a default" — rclrs 0.8 API
# Source: ros2-rust/ros2_rust tag v0.8.0, rclrs/src/parameter.rs
#   https://github.com/ros2-rust/ros2_rust/blob/v0.8.0/rclrs/src/parameter.rs
# Declaration starts with NodeState::declare_parameter(name) (rclrs/src/node.rs),
# which returns a ParameterBuilder<T>, finished by .mandatory() / .read_only() /
# .optional(). The builder methods that write a default value
# (all set ParameterBuilder::default_value) are:
#   impl ParameterBuilder<'a, T>:
#     pub fn default(mut self, value: T) -> Self
#   impl ParameterBuilder<'_, Arc<[T]>>:
#     pub fn default_from_iter(mut self, default_value: impl IntoIterator<Item = T>) -> Self
#   impl ParameterBuilder<'_, Arc<[Arc<str>]>>:
#     pub fn default_string_array<U>(mut self, default_value: U) -> Self
# So a violation is a call to .default( / .default_from_iter( /
# .default_string_array( in code (not in comments or string literals).
# Not treated as a default here (open question for the lead): a
# .discriminate(|_| Some(<const>)) closure can also inject a hard-coded
# initial value; it is not covered by these fixtures.

LINT=${LINT:-script/lint/param_no_default.sh}
FIX=test/fixtures/param_lint
failures=0

fail() {
	echo "FAIL: $*"
	failures=$((failures + 1))
}

finish() {
	if [ "$failures" -ne 0 ]; then
		echo "FAILED: $failures check(s) failed"
		exit 1
	fi
	echo "PASS"
	exit 0
}

# run_lint <args>...: sets $out and $rc
run_lint() {
	out=$(sh "$LINT" "$@" 2>&1)
	rc=$?
}

# Lines of $out that look like "<file>:<line>: <reason>".
report_lines() {
	printf '%s\n' "$out" | grep -E '^[^:]+:[0-9]+: .+'
}

# --- 0. lint exists ---------------------------------------------------------
if [ ! -f "$LINT" ]; then
	fail "$LINT does not exist"
	finish
fi

# --- 1. clean fixtures pass ------------------------------------------------
run_lint "$FIX/clean"
[ "$rc" -eq 0 ] || fail "clean fixtures: expected exit 0, got $rc; output:
$out"
if report_lines >/dev/null; then
	fail "clean fixtures: expected no violation lines, got:
$(report_lines)"
fi

# --- 2. each violation fixture alone: exit 1, exactly the expected line ----
# file|line
EXPECTED='single_line.rs|4
multi_line_chain.rs|7
default_from_iter.rs|6
default_string_array.rs|7
after_slashes_in_string.rs|6
after_block_comment.rs|5
after_escaped_char_literal.rs|6'

tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT

nfiles=0
for f in "$FIX"/violation/*.rs; do
	nfiles=$((nfiles + 1))
	name=${f##*/}
	exp=$(printf '%s\n' "$EXPECTED" | grep -F "$name|" | cut -d'|' -f2)
	if [ -z "$exp" ]; then
		fail "test bug: no expected line for fixture $name"
		continue
	fi
	# Copy the single file into its own dir so the lint scans just it.
	d="$tmpdir/${name%.rs}"
	mkdir -p "$d"
	cp "$f" "$d/"
	run_lint "$d"
	[ "$rc" -eq 1 ] || fail "$name: expected exit 1, got $rc; output:
$out"
	got=$(report_lines)
	if ! printf '%s\n' "$got" | grep -qE "(^|/)$name:$exp: .+"; then
		fail "$name: expected a line '<path>/$name:$exp: <reason>', got:
$out"
	fi
	count=$(printf '%s\n' "$got" | grep -c ':[0-9]*: ')
	[ "$count" -eq 1 ] || fail "$name: expected exactly 1 violation line, got $count:
$got"
done
[ "$nfiles" -ge 2 ] || fail "test bug: expected >= 2 violation fixtures, found $nfiles"

# --- 3. whole violation dir: every fixture reported -------------------------
run_lint "$FIX/violation"
[ "$rc" -eq 1 ] || fail "violation dir: expected exit 1, got $rc"
for spec in $EXPECTED; do
	name=${spec%%|*}
	exp=${spec#*|}
	report_lines | grep -qE "(^|/)$name:$exp: .+" ||
		fail "violation dir: missing report for $name:$exp"
done

# --- 4. several dirs at once: clean files never reported --------------------
run_lint "$FIX/clean" "$FIX/violation"
[ "$rc" -eq 1 ] || fail "clean+violation: expected exit 1, got $rc"
if report_lines | grep -q '/clean/'; then
	fail "clean+violation: clean files reported:
$(report_lines | grep '/clean/')"
fi
report_lines | grep -q 'single_line.rs:4: ' ||
	fail "clean+violation: violation in second dir not reported"

# --- 5. nonexistent path: exit 2 ---------------------------------------------
run_lint "$FIX/does-not-exist"
[ "$rc" -eq 2 ] || fail "nonexistent path: expected exit 2, got $rc"
run_lint "$FIX/clean" "$FIX/does-not-exist"
[ "$rc" -eq 2 ] || fail "clean + nonexistent path: expected exit 2, got $rc"

finish
