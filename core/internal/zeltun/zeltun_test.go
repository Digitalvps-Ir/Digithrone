package zeltun

import "testing"

func TestTunAddresses(t *testing.T) {
	cases := []struct {
		cidr string
		ip   string
		gw   string
	}{
		{"172.19.0.1/24", "172.19.0.1", "172.19.0.2"},
		{"10.8.0.2/16", "10.8.0.2", "10.8.0.3"},
		{"", "172.19.0.1", "172.19.0.2"},
		{"not-a-cidr", "172.19.0.1", "172.19.0.2"},
		{"fd00::1/64", "172.19.0.1", "172.19.0.2"},
	}
	for _, tc := range cases {
		ip, gw := TunAddresses(tc.cidr)
		if ip != tc.ip || gw != tc.gw {
			t.Fatalf("TunAddresses(%q) = %q, %q; want %q, %q", tc.cidr, ip, gw, tc.ip, tc.gw)
		}
	}
}
