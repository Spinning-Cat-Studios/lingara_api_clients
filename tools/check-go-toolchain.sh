#!/bin/sh
# check-go-toolchain.sh <go> — are `go` and its GOROOT the same Go release?
# (ADR 18.12.26r §3)
#
# A shell with one release's `go` first on PATH and GOROOT pointing at another
# fails every package with `compile: version … does not match go tool version`
# and then a page of `asm` usage text, naming no cause. This prints one line
# that does, and exits 1; on a match it prints nothing.
set -eu

go=${1:?usage: check-go-toolchain.sh <go>}

# `go version` prints `go version go1.27.4 darwin/arm64`.
release=$("$go" version | awk '{ print $3 }')
root=$("$go" env GOROOT)
held=$(head -n 1 "$root/VERSION" 2>/dev/null || echo "no VERSION file")

if [ "$release" != "$held" ]; then
    where=$(command -v "$go" || echo "$go")
    echo "✗ go is $release ($where) but GOROOT holds $held ($root): unset GOROOT, or put that release's go first on PATH"
    exit 1
fi
