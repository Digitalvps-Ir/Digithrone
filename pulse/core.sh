#!/bin/sh
set -eu
cd "$(dirname "$0")/../core"
export GOOS=windows GOARCH=amd64 CGO_ENABLED=0
mkdir -p ../pulse/out
go build -p 2 -trimpath -buildvcs=false -tags with_clash_api,with_wireguard,with_utls,with_quic,badlinkname,tfogo_checklinkname0 -ldflags "-w -s -checklinkname=0" -o ../pulse/out/PulseCore.exe ./cmd/pulsecore
go build -trimpath -buildvcs=false -ldflags "-w -s" -o ../pulse/out/PulseCtl.exe ./cmd/pulsectl
