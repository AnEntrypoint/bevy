#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
echo TREE $(git rev-parse --short HEAD)
cargo check --all-targets > /workspace/tmp/bevy/next/s3/native-warnings.out 2>&1
rc=$?
grep -E "^warning|^  *--> " /workspace/tmp/bevy/next/s3/native-warnings.out | paste - - | sed 's/\s\+/ /g' | head -80 | cut -c1-220
echo NATIVE_CHECK_RC $rc
