#!/usr/bin/env bats
setup() {
  load test_helper
  JF_SRC="${RS_SRC}/justfile"
  TMP="$(mktemp -d)"
  export HOME="${TMP}/home"
  mkdir -p "${HOME}"
  export GIT_CONFIG_GLOBAL="${HOME}/.gitconfig"
  git config --global user.name t
  git config --global user.email t@example.invalid
  git config --global init.defaultBranch main
  git config --global advice.detachedHead false
}

teardown() {
  rm -rf "${TMP}"
}

REF_RE='^[a-z0-9]+(([._]|__|-+)[a-z0-9]+)*(/[a-z0-9]+(([._]|__|-+)[a-z0-9]+)*)*(:[A-Za-z0-9_][A-Za-z0-9_.-]{0,127})?$'

make_repo() {
  local repo="$1" branch="$2"
  mkdir -p "${repo}/modules/frame_source"
  cp "${JF_SRC}" "${repo}/modules/frame_source/justfile"
  git -C "${repo}" init -q
  git -C "${repo}" checkout -q -b "${branch}"
  git -C "${repo}" add -A
  git -C "${repo}" commit -q -m init
}

ev() {
  local repo="$1" var="$2"
  shift 2
  (cd "${repo}/modules/frame_source" && just -f justfile "$@" --evaluate "${var}")
}

assert_ref() {
  local ref="$1"
  echo "ref=${ref}"
  [ -n "${ref}" ]
  [ "${#ref}" -le 255 ]
  grep -Eq "${REF_RE}" <<<"${ref}" || { echo "not a valid docker reference: ${ref}"; false; }
}

assert_both_valid() {
  local repo="$1" img timg
  img="$(ev "${repo}" image)" || { echo "evaluate image failed"; false; }
  timg="$(ev "${repo}" test_image)" || { echo "evaluate test_image failed"; false; }
  assert_ref "${img}"
  assert_ref "${timg}"
  [ "${img}" != "${timg}" ]
}

@test "image tag: different branches give different image and test_image" {
  make_repo "${TMP}/a" feat/20-image-tag
  make_repo "${TMP}/b" fix/16-once-max-age
  local ia ib ta tb
  ia="$(ev "${TMP}/a" image)"
  ib="$(ev "${TMP}/b" image)"
  ta="$(ev "${TMP}/a" test_image)"
  tb="$(ev "${TMP}/b" test_image)"
  echo "a: ${ia} ${ta}"
  echo "b: ${ib} ${tb}"
  [ "${ia}" != "${ib}" ]
  [ "${ta}" != "${tb}" ]
}

@test "image tag: two worktrees of one repo on different branches differ" {
  make_repo "${TMP}/main" main
  git -C "${TMP}/main" worktree add -q -b feat/20-image-tag "${TMP}/wt" >/dev/null
  local im iw tm tw
  im="$(ev "${TMP}/main" image)"
  iw="$(ev "${TMP}/wt" image)"
  tm="$(ev "${TMP}/main" test_image)"
  tw="$(ev "${TMP}/wt" test_image)"
  echo "main: ${im} ${tm}"
  echo "wt: ${iw} ${tw}"
  [ "${im}" != "${iw}" ]
  [ "${tm}" != "${tw}" ]
}

@test "image tag: the same branch gives the same value every time" {
  make_repo "${TMP}/a" feat/20-image-tag
  make_repo "${TMP}/c" feat/20-image-tag
  [ "$(ev "${TMP}/a" image)" = "$(ev "${TMP}/a" image)" ]
  [ "$(ev "${TMP}/a" test_image)" = "$(ev "${TMP}/a" test_image)" ]
  [ "$(ev "${TMP}/a" image)" = "$(ev "${TMP}/c" image)" ]
  [ "$(ev "${TMP}/a" test_image)" = "$(ev "${TMP}/c" test_image)" ]
}

@test "image tag: the branch name shows up sanitized and the module stays recognisable" {
  make_repo "${TMP}/a" feat/20-image-tag
  local img timg
  img="$(ev "${TMP}/a" image)"
  timg="$(ev "${TMP}/a" test_image)"
  echo "${img} ${timg}"
  [[ "${img}" == frame_source* ]]
  [[ "${timg}" == frame_source* ]]
  [[ "${img}" == *20-image-tag* ]]
  [[ "${timg}" == *20-image-tag* ]]
}

@test "image tag: a branch with slash and capitals gives a valid lowercase reference" {
  make_repo "${TMP}/a" Feature/ABC-Upper/Mixed_Case
  assert_both_valid "${TMP}/a"
  local img
  img="$(ev "${TMP}/a" image)"
  [[ "${img}" != *[A-Z]* ]]
  [[ "${img}" == *abc-upper* ]]
}

@test "image tag: a branch with characters docker does not allow gives a valid reference" {
  local b
  for b in 'feat/a+b#c@d' 'fix/ä_ö.ü' 'x/y.z--w' '_lead/trail_' 'a/b_-_.c'; do
    rm -rf "${TMP}/a"
    make_repo "${TMP}/a" "${b}"
    echo "branch=${b}"
    assert_both_valid "${TMP}/a"
  done
}

@test "image tag: a very long branch name gives a valid reference within docker limits" {
  local b
  b="feat/$(printf 'Long%.0s' $(seq 1 60))-Tail"
  make_repo "${TMP}/a" "${b}"
  assert_both_valid "${TMP}/a"
}

@test "image tag: detached HEAD gives a valid reference" {
  make_repo "${TMP}/a" feat/20-image-tag
  git -C "${TMP}/a" checkout -q --detach
  assert_both_valid "${TMP}/a"
}

@test "image tag: a directory outside any git repository gives a valid reference" {
  mkdir -p "${TMP}/plain/modules/frame_source"
  cp "${JF_SRC}" "${TMP}/plain/modules/frame_source/justfile"
  export GIT_CEILING_DIRECTORIES="${TMP}"
  if git -C "${TMP}/plain" rev-parse --git-dir 2>/dev/null; then false; fi
  assert_both_valid "${TMP}/plain"
}

@test "image tag: a manual image overrides the computed one" {
  make_repo "${TMP}/a" feat/20-image-tag
  local auto_t
  auto_t="$(ev "${TMP}/a" test_image)"
  [ "$(ev "${TMP}/a" image --set image my-image:manual)" = "my-image:manual" ]
  [ "$(ev "${TMP}/a" test_image --set image my-image:manual)" = "${auto_t}" ]
}

@test "image tag: a manual test_image overrides the computed one" {
  make_repo "${TMP}/a" feat/20-image-tag
  local auto_i
  auto_i="$(ev "${TMP}/a" image)"
  [ "$(ev "${TMP}/a" test_image --set test_image my-test:manual)" = "my-test:manual" ]
  [ "$(ev "${TMP}/a" image --set test_image my-test:manual)" = "${auto_i}" ]
}

@test "image tag: command-line overrides reach the build recipes" {
  make_repo "${TMP}/a" feat/20-image-tag
  local out
  out="$(cd "${TMP}/a/modules/frame_source" && just -f justfile --dry-run image=my-image:manual build-image 2>&1)"
  echo "${out}"
  grep -q -- '-t my-image:manual ' <<<"${out}"
  out="$(cd "${TMP}/a/modules/frame_source" && just -f justfile --dry-run test_image=my-test:manual build-test-image 2>&1)"
  echo "${out}"
  grep -q -- '-t my-test:manual ' <<<"${out}"
}

@test "image tag: two detached worktrees of one repo differ" {
  make_repo "${TMP}/main" main
  git -C "${TMP}/main" worktree add -q --detach "${TMP}/d1" >/dev/null
  git -C "${TMP}/main" worktree add -q --detach "${TMP}/d2" >/dev/null
  local i1 i2 t1 t2
  i1="$(ev "${TMP}/d1" image)"
  i2="$(ev "${TMP}/d2" image)"
  t1="$(ev "${TMP}/d1" test_image)"
  t2="$(ev "${TMP}/d2" test_image)"
  echo "d1: ${i1} ${t1}"
  echo "d2: ${i2} ${t2}"
  assert_ref "${i1}"
  assert_ref "${i2}"
  [ "${i1}" != "${i2}" ]
  [ "${t1}" != "${t2}" ]
}

@test "image tag: a detached worktree gives the same value every time" {
  make_repo "${TMP}/main" main
  git -C "${TMP}/main" worktree add -q --detach "${TMP}/d1" >/dev/null
  local first
  first="$(ev "${TMP}/d1" image)"
  git -C "${TMP}/d1" commit -q --allow-empty -m next
  [ "$(ev "${TMP}/d1" image)" = "${first}" ]
}
