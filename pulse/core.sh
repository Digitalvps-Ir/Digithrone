#!/bin/sh
set -eu
cd "$(dirname "$0")/../core"
export GOOS=windows GOARCH=amd64 CGO_ENABLED=0
mkdir -p ../pulse/out
go build -trimpath -buildvcs=false -ldflags "-w -s" -o ../pulse/out/PulseCtl.exe ./cmd/pulsectl
