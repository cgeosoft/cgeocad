#!/usr/bin/env bash
# The local gate of a release. It needs the private test suite. It checks:
# a clean tree, the suite at a pushed commit, clippy for both workspaces,
# the Windows and macOS cargo check, the suite (scripts/suite.sh), the model
# tests and the plugin builds. When all pass, it makes the annotated tag
# v<version> with the result lines that the GitHub workflow reads.
#
# Usage: scripts/release-check.sh [--dry-run]
#   --dry-run   Run all checks, then print the tag text. Make no tag.
# It does not push. Push the tag yourself.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

dry=0
for a in "$@"; do
    case "$a" in
        --dry-run) dry=1 ;;
        -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown argument $a" >&2; exit 1 ;;
    esac
done

stop() { echo "release-check: $*" >&2; exit 1; }
step() { echo; echo "== $*"; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag="v$version"

step "Clean tree"
[ -z "$(git status --porcelain --ignore-submodules=none)" ] || { git status --short; stop "the tree is not clean"; }
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && stop "the tag $tag exists"

step "Suite at a pushed commit"
[ -f suite/Cargo.toml ] || stop "the suite is missing: git submodule update --init --checkout suite"
want=$(git rev-parse HEAD:suite) || stop "HEAD has no suite pointer"
have=$(git -C suite rev-parse HEAD)
[ "$want" = "$have" ] || stop "suite/ is at $have, the code points to $want"
[ -z "$(git -C suite status --porcelain)" ] || stop "suite/ is not clean"
git -C suite fetch --quiet origin || stop "cannot fetch the suite"
[ -n "$(git -C suite branch -r --contains "$want")" ] || stop "the suite commit $want is not pushed"
echo "suite $want"

step "Clippy (code)"
cargo clippy --workspace --all-targets --locked -- -D warnings || stop "clippy of the code"
step "Clippy (suite)"
cp Cargo.lock suite/Cargo.lock
CARGO_TARGET_DIR="$root/target" cargo clippy --manifest-path suite/Cargo.toml --workspace --all-targets -- -D warnings \
    || stop "clippy of the suite"
step "Clippy (code with the tests of the suite)"
cargo clippy --workspace --all-targets --features suite --locked -- -D warnings || stop "clippy with the feature suite"

step "Windows and macOS cargo check"
cargo check --locked --target x86_64-pc-windows-msvc || stop "cargo check for Windows"
# From Linux the macOS check needs --no-default-features (wasmtime builds C
# code that needs the macOS SDK). The workflow builds the full app on macOS.
cargo check --locked --target aarch64-apple-darwin --no-default-features || stop "cargo check for macOS"

step "Test suite"
log=$(mktemp)
trap 'rm -f "$log"' EXIT
scripts/suite.sh | tee "$log"
[ "${PIPESTATUS[0]}" = 0 ] || stop "the test suite failed"
tests=$(sed -n 's/^Suite-Tests: //p' "$log" | tail -1)
[ -n "$tests" ] || stop "no test numbers"

step "Model tests"
suite/tools/test-models.sh --release || stop "the model tests failed"

step "Plugin builds"
scripts/build-plugins.sh || stop "the plugin build failed"

[ -z "$(git status --porcelain --ignore-submodules=none)" ] || { git status --short; stop "the checks changed the tree"; }

text="CgeoCAD $version

Suite-Result: pass
Suite-Commit: $want
Suite-Tests: $tests
Code-Tree: $(git rev-parse 'HEAD^{tree}')"

step "Tag $tag"
if [ $dry = 1 ]; then
    echo "Dry run. The tag text is:"
    echo "$text"
    exit 0
fi
git tag -a "$tag" -m "$text" || stop "git tag failed"
echo "$text"
echo
echo "Made the tag $tag. Put the line \"Suite-Tests: $tests\" into the release notes. Push the tag yourself."
