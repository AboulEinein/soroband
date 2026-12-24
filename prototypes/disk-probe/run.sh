#!/bin/zsh
# Repeats the measurements: macOS's log of the last 30 minutes, one full scan at
# background priority (about 10 minutes), a refresh at three budgets, and the list.
set -euo pipefail
cd "${0:A:h}"
cargo build --release --quiet
probe=$PWD/target/release/disk-probe
out=$PWD/target/disk
"$probe" changes 0.5
"$probe" scan "$out.txt"
for budget in 50000 100000 300000; do
  cp "$out.txt" "$out-$budget.txt"
  "$probe" refresh "$out-$budget.txt" $budget
done
"$probe" show "$out.txt"
