image := "frame_source-dev"

# Check the CI workflow (.github/workflows/ci.yaml) has the required `gate` job.
test-ci:
    {{just_executable()}} -f {{justfile_directory()}}/modules/frame_source/justfile build-image
    docker run --rm -u $(id -u):$(id -g) -v {{justfile_directory()}}:/work -w /work {{image}} python3 tests/ci_gate_test.py
