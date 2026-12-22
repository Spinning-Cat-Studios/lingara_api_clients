#!/bin/sh
# check-go-toolchain-test.sh — check-go-toolchain.sh against a stub `go`
# (ADR 18.12.26r AC9): silent exit 0 when `go version` and GOROOT/VERSION
# agree, exit 1 and the one-line reason when they differ. Needs no Go install.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/root"
cat > "$tmp/go" <<EOF
#!/bin/sh
case "\$1" in
    version) echo "go version go1.27.4 testos/testarch" ;;
    env) echo "$tmp/root" ;;
    *) exit 2 ;;
esac
EOF
chmod +x "$tmp/go"

fail() { echo "✗ check-go-toolchain-test: $1"; exit 1; }

echo "go1.27.4" > "$tmp/root/VERSION"
out=$(sh "$here/check-go-toolchain.sh" "$tmp/go") || fail "matching releases exited non-zero"
[ -z "$out" ] || fail "matching releases printed: $out"

printf 'go1.26.10\ntime 2026-12-01\n' > "$tmp/root/VERSION"
status=0
out=$(sh "$here/check-go-toolchain.sh" "$tmp/go") || status=$?
[ "$status" -eq 1 ] || fail "differing releases exited $status, not 1"
case "$out" in
    "✗ go is go1.27.4 ($tmp/go) but GOROOT holds go1.26.10 ($tmp/root): unset GOROOT, or put that release's go first on PATH") ;;
    *) fail "differing releases printed: $out" ;;
esac

echo "✓ check-go-toolchain: silent on a match, one line on a mismatch"
