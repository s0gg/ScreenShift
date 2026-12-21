#!/bin/sh
# Runs the tests on Windows from WSL. Arguments are passed on to `cargo test`.
# cargo-xwin uses wine by default, so replace the runner to start the exe directly.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=env
exec cargo xwin test --target x86_64-pc-windows-msvc "$@"
