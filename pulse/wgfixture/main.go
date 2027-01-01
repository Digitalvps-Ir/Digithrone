package main

import (
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"fmt"
	"golang.zx2c4.com/wireguard/conn"
	"golang.zx2c4.com/wireguard/device"
	"golang.zx2c4.com/wireguard/tun/netstack"
	"net"
	"net/http"
	"net/netip"
	"os"
)

func check(e error) {
	if e != nil {
		panic(e)
	}
}
func main() {
	if len(os.Args) != 2 || os.Args[1] != "--pipe" {
		os.Exit(2)
	}
	if st, err := os.Stdout.Stat(); err != nil || st.Mode()&os.ModeNamedPipe == 0 {
		os.Exit(2)
	}
	a, e := ecdh.X25519().GenerateKey(rand.Reader)
	check(e)
	b, e := ecdh.X25519().GenerateKey(rand.Reader)
	check(e)
	tun, stack, e := netstack.CreateNetTUN([]netip.Addr{netip.MustParseAddr("192.0.2.17"), netip.MustParseAddr("198.51.100.17")}, nil, 1380)
	check(e)
	dev := device.NewDevice(tun, conn.NewDefaultBind(), device.NewLogger(device.LogLevelSilent, ""))
	defer dev.Close()
	check(dev.IpcSet(fmt.Sprintf("private_key=%x\nlisten_port=51848\npublic_key=%x\nallowed_ip=192.0.2.10/32\n", a.Bytes(), b.PublicKey().Bytes())))
	check(dev.Up())
	ln, e := stack.ListenTCP(&net.TCPAddr{Port: 8080})
	check(e)
	fmt.Println(base64.StdEncoding.EncodeToString(b.Bytes()), base64.StdEncoding.EncodeToString(a.PublicKey().Bytes()))
	go func() { os.Stdin.Read(make([]byte, 1)); ln.Close() }()
	http.Serve(ln, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("X-Verified-Peer", "wg-fixture")
		w.WriteHeader(204)
	}))
}
