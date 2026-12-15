ci_image := "ghcr.io/ycpss91255-lab/ros_node-rs:main-rust-base"
root := justfile_directory()

test:
    just -f "{{root}}/justfile" test-ci
    for j in "{{root}}"/modules/*/justfile; do just -f "$j" test || exit 1; done

test-ci:
    docker run --rm -u "$(id -u):$(id -g)" -v "{{root}}:/repo:ro" -w /repo \
        {{ci_image}} python3 -I tests/ci/ci_workflow_test.py
    docker run --rm -u "$(id -u):$(id -g)" -v "{{root}}:/repo:ro" -w /repo {{ci_image}} python3 -I tests/ci/comment_check_test.py
    docker run --rm -u "$(id -u):$(id -g)" -v "{{root}}:/repo:ro" -w /repo {{ci_image}} python3 -I tests/ci/changelog_test.py

lint:
    docker run --rm -u "$(id -u):$(id -g)" -v "{{root}}:/repo:ro" -w /repo {{ci_image}} python3 -I tests/ci/comment_check.py /repo
    for j in "{{root}}"/modules/*/justfile; do just -f "$j" lint || exit 1; done

[no-exit-message]
e2e:
    @just -f "{{root}}/modules/frame_source/justfile" e2e
