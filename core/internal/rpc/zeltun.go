package rpc

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net"
	"runtime"
	"strings"
	"sync"
	"time"

	"ThroneCore/gen"
	"ThroneCore/internal/zeltun"
)

var zeltunLogDone chan struct{}

func stopZeltunLog() {
	if zeltunLogDone != nil {
		close(zeltunLogDone)
		zeltunLogDone = nil
	}
}

func stopZeltunTun() {
	stopZeltunLog()
	if err := zeltun.Stop(); err != nil {
		log.Printf("[Zeltun] stop failed: %v", err)
	}
}

// collectServerIPs finds remote server addresses in the generated configs and resolves
// hostnames before the tunnel takes over routing, so Zeltun can install bypass /32 routes
// for the proxy servers and the core can dial them without looping through the tunnel.
func collectServerIPs(configs ...string) []string {
	seenHost := map[string]struct{}{}
	var hosts []string
	var walk func(value any)
	walk = func(value any) {
		switch typed := value.(type) {
		case map[string]any:
			for key, child := range typed {
				if key == "server" {
					if text, ok := child.(string); ok {
						host := strings.TrimSpace(text)
						if host != "" {
							if _, exists := seenHost[host]; !exists {
								seenHost[host] = struct{}{}
								hosts = append(hosts, host)
							}
						}
					}
				}
				walk(child)
			}
		case []any:
			for _, child := range typed {
				walk(child)
			}
		}
	}
	for _, raw := range configs {
		if strings.TrimSpace(raw) == "" {
			continue
		}
		var doc map[string]any
		if err := json.Unmarshal([]byte(raw), &doc); err != nil {
			continue
		}
		for _, section := range []string{"outbounds", "endpoints"} {
			walk(doc[section])
		}
	}
	result := make([]string, 0, len(hosts))
	seenIP := map[string]struct{}{}
	addIP := func(ip net.IP) {
		v4 := ip.To4()
		if v4 == nil {
			return
		}
		text := v4.String()
		if text == "0.0.0.0" || text == "127.0.0.1" {
			return
		}
		if _, ok := seenIP[text]; ok {
			return
		}
		seenIP[text] = struct{}{}
		result = append(result, text)
	}
	var hostnames []string
	for _, host := range hosts {
		if ip := net.ParseIP(host); ip != nil {
			addIP(ip)
		} else {
			hostnames = append(hostnames, host)
		}
	}
	// Resolve in parallel with one short deadline so several chain hops do not delay the start.
	if len(hostnames) > 0 {
		var wg sync.WaitGroup
		var mu sync.Mutex
		ctx, cancel := context.WithTimeout(context.Background(), 1500*time.Millisecond)
		defer cancel()
		for _, host := range hostnames {
			wg.Add(1)
			go func(host string) {
				defer wg.Done()
				addrs, err := net.DefaultResolver.LookupIPAddr(ctx, host)
				if err != nil {
					return
				}
				mu.Lock()
				for _, addr := range addrs {
					addIP(addr.IP)
				}
				mu.Unlock()
			}(host)
		}
		wg.Wait()
	}
	return result
}

func isZeltunTun(in *gen.LoadConfigReq) bool {
	return strings.EqualFold(strings.TrimSpace(in.GetTunEngine()), "zeltun")
}

// startZeltunTun starts the optional Zeltun engine after sing-box is listening.
// Caller holds lifecycleMu and has already published the box; on error it rolls the box back.
func startZeltunTun(in *gen.LoadConfigReq) error {
	if runtime.GOOS != "windows" {
		return errors.New("the Zeltun engine is only available on Windows")
	}
	port := in.GetZeltunSocksPort()
	if port == 0 {
		return errors.New("the Zeltun engine needs the local SOCKS port")
	}
	if port > 65535 {
		return fmt.Errorf("invalid Zeltun SOCKS port %d", port)
	}
	configs := []string{in.GetCoreConfig(), in.GetXrayConfig()}
	configs = append(configs, in.GetXrayFullConfigs()...)
	tunIP, tunGW := zeltun.TunAddresses(in.GetTunIpv4Cidr())
	opts := zeltun.Options{
		SocksAddr:     fmt.Sprintf("127.0.0.1:%d", port),
		InterfaceName: "throne-zeltun",
		TunIP:         tunIP,
		TunGW:         tunGW,
		MTU:           int(in.GetZeltunMtu()),
		SplitMode:     in.GetZeltunSplitMode(),
		SplitApps:     in.GetZeltunSplitApps(),
		BypassIPs:     collectServerIPs(configs...),
		BlockIPv6:     !in.GetZeltunIpv6(),
	}
	if err := zeltun.Start(opts); err != nil {
		_ = zeltun.Stop()
		return err
	}
	done := make(chan struct{})
	zeltunLogDone = done
	go zeltun.LogLoop(done, func(line string) { log.Println(line) })
	return nil
}
