#!/bin/sh
CHECK=test/lib/readme_check.py
FIX=test/fixtures/readme/good
ROOT_README=${1:-${ROOT_README:-../../README.md}}
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
failures=0

fail() {
	echo "FAIL: $*"
	failures=$((failures + 1))
}

pass() {
	echo "ok:   $*"
}

broken() {
	name=$1 expr=$2 expect=$3 file=${4:-README.md}
	d="$TMP/$name"
	rm -rf "$d" && mkdir -p "$d" && cp -R "$FIX/." "$d/"
	sed -i "$expr" "$d/$file"
	out=$(python3 -I "$CHECK" "$d" "$d/ROOT_README.md" 2>&1)
	rc=$?
	if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep '^FAIL:' | grep -qF "$expect"; then
		pass "checker rejects: $name"
	else
		fail "checker rejects: $name (exit $rc, want 1 and a FAIL line with '$expect')"
		printf '%s\n' "$out" | grep '^FAIL:'
	fi
}

out=$(python3 -I "$CHECK" "$FIX" "$FIX/ROOT_README.md" 2>&1)
rc=$?
if [ "$rc" -eq 0 ]; then
	pass "checker accepts the good fixture"
else
	fail "checker accepts the good fixture (exit $rc)"
	printf '%s\n' "$out"
fi

rm -f "$TMP/no_readme/README.md"
out=$(python3 -I "$CHECK" "$TMP/no_readme" "$TMP/no_readme/ROOT_README.md" 2>&1)
if [ $? -eq 1 ] && printf '%s\n' "$out" | grep -q '^FAIL: modules/frame_source/README.md exists'; then
	pass "checker rejects: README missing"
else
	fail "checker rejects: README missing"
fi
broken heading_purpose 's/^## 用途/## 簡介/' "heading 用途"
broken heading_io 's/^## 輸入與輸出/## 介面/' "heading 輸入輸出"
broken heading_params 's/^## 參數與預設值/## 參數/' "heading 參數與預設值"
broken heading_usage 's/^## 使用方式/## 其他/' "heading 使用方式"
broken port_type_missing 's/`sensor_msgs\/msg\/Image`/image/' "port color with type sensor_msgs/msg/Image"
broken port_missing '/^| `frame`/d' "port frame"
broken param_missing '/`buffer_size`/d' "parameter buffer_size"
broken default_wrong 's/| `scheduler.input_buffer` | `8` |/| `scheduler.input_buffer` | `9` |/' "parameter scheduler.input_buffer with its default 8"
broken default_from_param_file 's/input_buffer: 8/input_buffer: 16/' "parameter scheduler.input_buffer with its default 16" config/frame_source.param.yaml
broken bool_default 's/`true`/`false`/' "parameter scheduler.wiring.enabled with its default true"
broken default_only_as_prefix 's/| `buffer_size` | 10 |/| `buffer_size` | 100 |/' "parameter buffer_size with its default 10"
broken pattern_missing '/`topics.<dir>.<port>`/d' "parameter topics.input.color"
broken pattern_too_narrow 's/qos.{input,output}.\*.reliability/qos.output.*.reliability/' "parameter qos.input.color.reliability"
broken backstep_missing '/倒退/d' "CONTINUOUS backstep beyond tolerance_ns is published with a warn log"
broken inputs_param_missing '/`inputs.depth.enabled`/d' "parameter inputs.depth.enabled with its default true"
broken inputs_default_from_param_file '/^      depth:$/,/enabled/s/true/false/' "parameter inputs.depth.enabled with its default false" config/frame_source.param.yaml
broken empty_msg_missing '/空訊息/d' "disabled depth / camera_info are published as empty messages"
broken example_missing '/^```yaml/,/^```$/d' "color-only example param file"
broken example_depth_on '/^      depth:$/,/enabled/s/false/true/' "color-only example param file"
broken example_not_yaml 's/^```yaml/```sh/' "color-only example param file"
broken home_path 's/^Fixture for/See \/home\/someone\/ws for/' "no home directory path"
broken home_tilde 's/^Fixture for/See ~\/ws for/' "no home directory path"
broken root_no_link 's/(modules\/frame_source\/README.md)//' "root README lists frame_source" ROOT_README.md
broken root_placeholder '$a 佔位中，尚未實作。' "root README no longer a placeholder" ROOT_README.md

out=$(python3 -I "$CHECK" . "$ROOT_README" 2>&1)
rc=$?
printf '%s\n' "$out"
if [ "$rc" -eq 0 ]; then
	pass "README.md of frame_source and the root README"
else
	fail "README.md of frame_source and the root README (see FAIL lines above)"
fi

if [ "$failures" -gt 0 ]; then
	echo "readme_test: $failures failure(s)"
	exit 1
fi
echo "readme_test: all passed"
