// Package zeltun is a thin wrapper around the optional Zeltun Windows TUN engine.
// Zeltun turns a local SOCKS5 endpoint into a Wintun tunnel with its own per-app split
// rules; it is loaded only when the user selects the Zeltun engine in TUN settings.
package zeltun

import (
	"net/netip"
	"strings"
)

// Options describes one Zeltun session. The core (sing-box) listens on SocksAddr and
// carries the actual proxy routing; Zeltun only owns the Wintun adapter and split rules.
type Options struct {
	SocksAddr     string
	InterfaceName string
	TunIP         string
	TunGW         string
	MTU           int
	SplitMode     string
	SplitApps     []string
	BypassIPs     []string
	BlockIPv6     bool
}

// TunAddresses derives the adapter address and gateway from the configured IPv4 CIDR.
// Zeltun's adapter uses a /16 mask, so both addresses stay on the same subnet.
func TunAddresses(cidr string) (string, string) {
	const (
		defaultIP = "172.19.0.1"
		defaultGW = "172.19.0.2"
	)
	text := strings.TrimSpace(cidr)
	var addr netip.Addr
	if prefix, err := netip.ParsePrefix(text); err == nil {
		addr = prefix.Addr()
	} else if parsed, err := netip.ParseAddr(text); err == nil {
		addr = parsed
	}
	addr = addr.Unmap()
	if !addr.Is4() || addr.IsUnspecified() {
		return defaultIP, defaultGW
	}
	gateway := addr.Next()
	if !gateway.IsValid() {
		return defaultIP, defaultGW
	}
	return addr.String(), gateway.String()
}
