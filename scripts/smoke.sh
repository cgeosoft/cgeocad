#!/usr/bin/env bash
# Smoke test of a built binary: the commands run and give output. It does
# not compare values. The tests of the values are in the private test suite.
#
# Usage: scripts/smoke.sh [--bin PATH] [--no-openscad] [--gpu-out FILE]
#   --bin PATH      The binary (default: target/release/cgeocad, else target/debug/cgeocad)
#   --no-openscad   Only the commands without OpenSCAD: version, params, gpu-test
#   --gpu-out FILE  Where gpu-test writes its picture (default: a temporary file)
# Steps: version; params, export (STL, 3MF), slice and parts-list of two
# examples; project check of the example projects and the GLB export of one;
# gpu-test. gpu-test without a graphics adapter gives "not tested" and does
# not fail the smoke test.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

bin=
openscad=1
gpu_out=
while [ $# -gt 0 ]; do
    case "$1" in
        --bin) bin=${2:?--bin needs a path}; shift 2 ;;
        --no-openscad) openscad=0; shift ;;
        --gpu-out) gpu_out=${2:?--gpu-out needs a file}; shift 2 ;;
        -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown argument $1" >&2; exit 1 ;;
    esac
done
if [ -z "$bin" ]; then
    for b in target/release/cgeocad target/release/cgeocad.exe target/debug/cgeocad target/debug/cgeocad.exe; do
        [ -x "$b" ] && { bin=$b; break; }
    done
fi
[ -n "$bin" ] && [ -x "$bin" ] || { echo "no binary: build with cargo build --release" >&2; exit 1; }

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# A new config folder: no stored values of the app. The OpenSCAD binary is
# found on the PATH.
export XDG_CONFIG_HOME="$out/config" XDG_DATA_HOME="$out/data" XDG_CACHE_HOME="$out/cache"
[ -n "$gpu_out" ] || gpu_out="$out/gpu-test.png"

fail=0
step() {
    local name=$1; shift
    local log
    if log=$("$@" 2>&1) && [ -n "$log" ]; then
        printf '%-34s ok\n' "$name"
    else
        printf '%-34s FAIL\n' "$name"
        echo "$log" | tail -5 | sed 's/^/    /'
        fail=1
    fi
}
# A step that must also write a file that is not empty.
file_step() {
    local name=$1 file=$2; shift 2
    if "$@" >"$out/log" 2>&1 && [ -s "$file" ]; then
        printf '%-34s ok\n' "$name"
    else
        printf '%-34s FAIL\n' "$name"
        tail -5 "$out/log" | sed 's/^/    /'
        fail=1
    fi
}

step "version" "$bin" --version
for f in workbench/bracket storage-room/wall-shelf; do
    m=$(basename "$f")
    step "params $m" "$bin" params "examples/$f.scad"
    [ $openscad = 1 ] || continue
    file_step "export $m.stl" "$out/$m.stl" "$bin" export "examples/$f.scad" -o "$out/$m.stl"
    file_step "export $m.3mf" "$out/$m.3mf" "$bin" export "examples/$f.scad" -o "$out/$m.3mf"
    step "slice $m" "$bin" slice "examples/$f.scad"
    step "parts-list $m" "$bin" parts-list "examples/$f.scad"
done
for p in desk workbench storage-room garden; do
    step "project check $p" "$bin" project check "examples/$p/$p.cgeocad"
done
if [ $openscad = 1 ]; then
    file_step "export workbench.glb" "$out/workbench.glb" \
        "$bin" export examples/workbench/workbench.cgeocad -o "$out/workbench.glb"
fi

"$bin" gpu-test -o "$gpu_out" >"$out/log" 2>&1
code=$?
case $code in
    0) printf '%-34s ok\n' "gpu-test" ;;
    3) printf '%-34s not tested\n' "gpu-test"
       [ -n "${GITHUB_ACTIONS:-}" ] && echo "::warning::gpu-test: not tested, no graphics adapter" ;;
    *) printf '%-34s FAIL\n' "gpu-test"; fail=1 ;;
esac
sed 's/^/    /' "$out/log"

[ $fail = 0 ] && echo "smoke test: pass" || echo "smoke test: FAIL"
exit $fail
