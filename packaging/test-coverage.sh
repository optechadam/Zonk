#!/bin/sh
# Checks coverage-by-crate.sh against small reports of its own: packaging/test-coverage.sh
set -eu

check=$(cd "$(dirname "$0")" && pwd)/coverage-by-crate.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "coverage-by-crate.sh is wrong: $1" >&2
    exit 1
}

# A report in the shape cargo llvm-cov writes, with one file for each "path covered count".
report() {
    files=""
    for file in "$@"; do
        set -- $file
        files="$files${files:+,}{\"filename\":\"$1\",\"summary\":{\"lines\":{\"count\":$3,\"covered\":$2}}}"
    done
    echo "{\"data\":[{\"files\":[$files],\"totals\":{}}],\"type\":\"llvm.coverage.json.export\"}" > "$work/report.json"
}
passes() {
    "$check" "$work/report.json" > "$work/said" 2>&1 || fail "it failed $1: $(cat "$work/said")"
}
fails() {
    if "$check" "$work/report.json" > "$work/said" 2>&1; then
        fail "it passed $1: $(cat "$work/said")"
    fi
}
said() {
    grep -qF "$1" "$work/said" || fail "it said \"$(cat "$work/said")\", without \"$1\""
}
not_said() {
    ! grep -qF "$1" "$work/said" || fail "it said \"$(cat "$work/said")\", with \"$1\""
}

root=/home/runner/work/Zonk/Zonk/crates

# The total is 95%, but the small crate is at 50%.
report "$root/big/src/lib.rs 940 980" "$root/big/src/more.rs 10 10" "$root/small/src/lib.rs 5 10"
fails "a crate under 90%"
said "small runs only 50.00% of its lines. Each crate needs 90% or more."
said "big             95.95% (950 of 990 lines)"
said "small           50.00% (5 of 10 lines)"
not_said "big runs only"

# Every crate at 90% or more, one of them exactly at 90%.
report "$root/big/src/lib.rs 99 100" "$root/small/src/lib.rs 9 10" "$root/small/tests/it.rs 0 0"
passes "every crate at 90% or more"
said "big             99.00% (99 of 100 lines)"
said "small           90.00% (9 of 10 lines)"

# Just under 90% fails, and doesn't show as 90.00%.
report "$root/big/src/lib.rs 89999 100000"
fails "a crate at 89.999%"
said "big runs only 89.99% of its lines"

# A crate with no lines at all passes, without dividing by zero.
report "$root/big/src/lib.rs 9 10" "$root/empty/src/lib.rs 0 0"
passes "a crate with no lines"
said "empty          no lines to run"

# A checkout whose own path has a crates folder in it still finds each crate's name.
report "/home/someone/crates/Zonk/crates/big/src/lib.rs 1 10"
fails "a crate under 90% in a folder called crates"
said "big runs only 10.00%"
not_said "Zonk"

# Files outside crates/ count for no crate.
report "/home/runner/work/Zonk/Zonk/build.rs 0 10" "$root/big/src/lib.rs 10 10"
passes "a file outside crates/"
not_said "build.rs"

# Nothing to check is a failure, not a pass.
report
fails "a report with no files"
said "no files under crates/"
echo "" > "$work/report.json"
fails "an empty report"
echo "not json" > "$work/report.json"
fails "a report that isn't JSON"
rm "$work/report.json"
fails "a report that isn't there"
if "$check" > /dev/null 2>&1; then
    fail "it ran without a report"
fi
echo "coverage-by-crate.sh is right."
