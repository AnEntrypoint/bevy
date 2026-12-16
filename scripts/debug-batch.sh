#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
bash scripts/flight-sections.sh
bash scripts/albedo-passes.sh
exit 0
