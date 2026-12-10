#!/bin/sh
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

run_lint() {
	out=$(sh "$LINT" "$@" 2>&1)
	rc=$?
}

report_lines() {
	printf '%s\n' "$out" | grep -E '^[^:]+:[0-9]+: .+'
}

if [ ! -f "$LINT" ]; then
	fail "$LINT does not exist"
	finish
fi

run_lint "$FIX/clean"
[ "$rc" -eq 0 ] || fail "clean fixtures: expected exit 0, got $rc; output:
$out"
if report_lines >/dev/null; then
	fail "clean fixtures: expected no violation lines, got:
$(report_lines)"
fi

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

run_lint "$FIX/violation"
[ "$rc" -eq 1 ] || fail "violation dir: expected exit 1, got $rc"
for spec in $EXPECTED; do
	name=${spec%%|*}
	exp=${spec#*|}
	report_lines | grep -qE "(^|/)$name:$exp: .+" ||
		fail "violation dir: missing report for $name:$exp"
done

run_lint "$FIX/clean" "$FIX/violation"
[ "$rc" -eq 1 ] || fail "clean+violation: expected exit 1, got $rc"
if report_lines | grep -q '/clean/'; then
	fail "clean+violation: clean files reported:
$(report_lines | grep '/clean/')"
fi
report_lines | grep -q 'single_line.rs:4: ' ||
	fail "clean+violation: violation in second dir not reported"

run_lint "$FIX/does-not-exist"
[ "$rc" -eq 2 ] || fail "nonexistent path: expected exit 2, got $rc"
run_lint "$FIX/clean" "$FIX/does-not-exist"
[ "$rc" -eq 2 ] || fail "clean + nonexistent path: expected exit 2, got $rc"

finish
