#!/bin/sh
# Checks that tests run at least 90% of the lines of each crate: packaging/coverage-by-crate.sh <report>
# <report> is the JSON that `cargo llvm-cov report --json --summary-only` writes. Its files are
# added up by the folder under crates/ they are in; files outside crates/ count for no crate. Prints one line for each crate, and fails
# naming each crate under 90%. A crate with no lines to run passes.
set -eu

if [ "$#" -ne 1 ]; then
    echo "Use: packaging/coverage-by-crate.sh <report>" >&2
    exit 2
fi
report=$1

# One line for each crate: its name, the lines the tests ran and all its lines.
rows=$(jq -r '
    [.data[].files[]
        | (.filename | capture("^(.*/)?crates/(?<crate>[^/]+)/").crate) as $crate
        | {crate: $crate, covered: .summary.lines.covered, count: .summary.lines.count}]
    | group_by(.crate)[]
    | "\(.[0].crate) \(map(.covered) | add) \(map(.count) | add)"
' "$report")

if [ -z "$rows" ]; then
    echo "The coverage report has no files under crates/, so no crate can be checked." >&2
    exit 1
fi

echo "$rows" | awk '
    {
        crate = $1; covered = $2; count = $3
        if (count == 0) {
            printf "%-14s no lines to run\n", crate
            next
        }
        # Cut to two places, never rounded up, so a crate under 90% never shows 90.00%.
        percent = sprintf("%.2f", int(10000 * covered / count) / 100)
        printf "%-14s %6s%% (%d of %d lines)\n", crate, percent, covered, count
        # Whole numbers, so a crate at exactly 90% is never failed by rounding.
        if (covered * 10 < count * 9) {
            low = low sprintf("%s runs only %s%% of its lines. Each crate needs 90%% or more.\n", crate, percent)
        }
    }
    END {
        if (low != "") {
            printf "%s", low > "/dev/stderr"
            exit 1
        }
    }
'
