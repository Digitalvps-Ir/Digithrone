package rpc

import (
	"context"
	"encoding/json"
	"net"
	"net/netip"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	"ThroneCore/internal/boxmain"
	"github.com/sagernet/sing-box/adapter"
	M "github.com/sagernet/sing/common/metadata"
)

// This is a data-plane check on the actual endpoint. The routing table (in
// particular a Direct rule) must never satisfy the WireGuard health check.
func watchWireGuard(box *boxmain.Box) {
	if runtime.GOOS != "windows" {
		return
	}
	cwd, err := os.Getwd()
	if err != nil || filepath.Base(cwd) != "config" || !strings.HasPrefix(filepath.Base(filepath.Dir(cwd)), "session-") {
		return
	}
	path := filepath.Join(cwd, "digithrone-wg.json")
	info, err := os.Lstat(path)
	if err != nil || !info.Mode().IsRegular() || info.Size() > 2048 {
		return
	}
	var plan struct {
		Targets []netip.AddrPort
		Nonce   string
		Port    uint16
	}
	data, err := os.ReadFile(path)
	if err != nil || json.Unmarshal(data, &plan) != nil || len(plan.Nonce) != 64 || plan.Port < 1024 || len(plan.Targets) < 1 || len(plan.Targets) > 3 {
		return
	}
	for _, dst := range plan.Targets {
		if !dst.Addr().IsGlobalUnicast() || dst.Addr().Zone() != "" || dst.Port() == 0 {
			return
		}
	}
	var peer adapter.Endpoint
	for _, ep := range box.Endpoint().Endpoints() {
		if ep.Type() == "wireguard" {
			if peer != nil {
				return
			}
			peer = ep
		}
	}
	if peer == nil {
		return
	}
	ctx := box.Context()
	go func() {
		address := netip.AddrPortFrom(netip.MustParseAddr("127.0.0.1"), plan.Port)
		for ctx.Err() == nil {
			// Establishing TCP through the peer requires authenticated return traffic.
			ms := -1
			for _, dst := range plan.Targets {
				start := time.Now()
				cctx, cancel := context.WithTimeout(ctx, 4*time.Second)
				c, err := peer.DialContext(cctx, "tcp", M.SocksaddrFromNetIP(dst))
				cancel()
				if err == nil {
					ms = int(time.Since(start).Milliseconds())
					c.Close()
					break
				}
				if ctx.Err() != nil {
					return
				}
			}
			if ctx.Err() != nil {
				return
			}
			conn, err := net.DialTimeout("udp4", address.String(), time.Second)
			if err == nil {
				payload, _ := json.Marshal(struct {
					Nonce string
					MS    int
				}{plan.Nonce, ms})
				conn.Write(payload)
				conn.Close()
			}
			select {
			case <-ctx.Done():
				return
			case <-time.After(12 * time.Second):
			}
		}
	}()
}
