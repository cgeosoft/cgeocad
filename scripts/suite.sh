#!/usr/bin/env bash
# Runs the private test suite: the checks of the suite workspace and the tests
# of the code files (feature "suite"). The suite is the git submodule suite/.
# Without access to it, the script ends with exit code 2.
#
# Usage: scripts/suite.sh [-p CRATE] [-- TEST ARGUMENTS]
#   -p CRATE   Run the tests of one crate only: a check crate of the suite,
#              or a crate of the code with its tests in the suite.
# The last line gives the sum: "Suite-Tests: N passed, N failed, N ignored".
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

crate=
rest=()
while [ $# -gt 0 ]; do
    case "$1" in
        -p) crate=${2:?-p needs a crate name}; shift 2 ;;
        --) shift; rest=("$@"); break ;;
        -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown argument $1" >&2; exit 1 ;;
    esac
done

if [ ! -f suite/Cargo.toml ]; then
    git submodule update --init --checkout suite >/dev/null 2>&1
fi
if [ ! -f suite/Cargo.toml ]; then
    echo "The test suite is private. The code builds and runs without it." >&2
    echo "Pull requests are tested by the owner." >&2
    exit 2
fi

# The suite builds with the versions that ship.
cp Cargo.lock suite/Cargo.lock
export CARGO_TARGET_DIR="$root/target"

log=$(mktemp)
trap 'rm -f "$log"' EXIT
fail=0

run() {
    echo "== $*" >&2
    "$@" 2>&1 | tee -a "$log"
    [ "${PIPESTATUS[0]}" = 0 ] || fail=1
}

# Some checks run the debug binary.
cargo build --quiet || exit 1

if [ -z "$crate" ] || [[ "$crate" == check-* ]]; then
    sel=(--workspace)
    [ -n "$crate" ] && sel=(-p "$crate")
    run cargo test --no-fail-fast --manifest-path suite/Cargo.toml "${sel[@]}" -- "${rest[@]}"
fi
if [ -z "$crate" ] || [[ "$crate" != check-* ]]; then
    sel=(--workspace)
    [ -n "$crate" ] && sel=(-p "$crate")
    run cargo test --no-fail-fast "${sel[@]}" --features suite -- "${rest[@]}"
fi

sum() { grep -E '^test result:' "$log" | grep -oE "[0-9]+ $1" | awk '{s += $1} END {print s + 0}'; }
passed=$(sum passed)
failed=$(sum failed)
ignored=$(sum ignored)
[ "$failed" = 0 ] || fail=1
echo "Suite-Tests: $passed passed, $failed failed, $ignored ignored"
exit $fail
