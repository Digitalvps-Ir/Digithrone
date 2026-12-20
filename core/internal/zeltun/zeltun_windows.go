//go:build windows

package zeltun

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

const (
	modeGlobal  = 0
	modeInclude = 1
	modeExclude = 2

	optBlockQuic = 1 << 0
	optMssClamp  = 1 << 1
	optSniSniff  = 1 << 2
	optBypassLan = 1 << 3
	optGamingQos = 1 << 4
	optCleanDns  = 1 << 5

	defaultOptions = optBlockQuic | optBypassLan | optGamingQos | optCleanDns
	defaultMSS     = 1360
)

type bridge struct {
	dll *windows.LazyDLL
	mu  sync.Mutex

	start       *windows.LazyProc
	stop        *windows.LazyProc
	setRules    *windows.LazyProc
	setOptions  *windows.LazyProc
	configure   *windows.LazyProc
	setDNS      *windows.LazyProc
	setBehavior *windows.LazyProc
	addBypass   *windows.LazyProc
	clearBypass *windows.LazyProc
	cleanup     *windows.LazyProc
	pollLog     *windows.LazyProc
	lastErr     *windows.LazyProc
}

var (
	instanceMu sync.Mutex
	instance   *bridge
)

func load() (*bridge, error) {
	instanceMu.Lock()
	defer instanceMu.Unlock()
	if instance != nil {
		return instance, nil
	}
	exe, err := os.Executable()
	if err != nil {
		return nil, fmt.Errorf("resolve core path: %w", err)
	}
	dllPath := filepath.Join(filepath.Dir(exe), "zeltun.dll")
	if _, err := os.Stat(dllPath); err != nil {
		return nil, fmt.Errorf("Zeltun engine is selected, but zeltun.dll was not found next to the core: %w", err)
	}
	dll := windows.NewLazyDLL(dllPath)
	if err := dll.Load(); err != nil {
		return nil, fmt.Errorf("load zeltun.dll: %w", err)
	}
	b := &bridge{
		dll:         dll,
		start:       dll.NewProc("zeltun_start"),
		stop:        dll.NewProc("zeltun_stop"),
		setRules:    dll.NewProc("zeltun_set_rules"),
		setOptions:  dll.NewProc("zeltun_set_options"),
		configure:   dll.NewProc("zeltun_configure_adapter"),
		setDNS:      dll.NewProc("zeltun_set_dns"),
		setBehavior: dll.NewProc("zeltun_set_tun_behavior"),
		addBypass:   dll.NewProc("zeltun_add_bypass_ip"),
		clearBypass: dll.NewProc("zeltun_clear_bypass_ips"),
		cleanup:     dll.NewProc("zeltun_cleanup_stale"),
		pollLog:     dll.NewProc("zeltun_poll_log"),
		lastErr:     dll.NewProc("zeltun_get_last_error"),
	}
	required := []struct {
		name string
		proc *windows.LazyProc
	}{
		{"zeltun_start", b.start},
		{"zeltun_stop", b.stop},
		{"zeltun_set_rules", b.setRules},
		{"zeltun_set_options", b.setOptions},
		{"zeltun_configure_adapter", b.configure},
		{"zeltun_set_dns", b.setDNS},
		{"zeltun_set_tun_behavior", b.setBehavior},
		{"zeltun_add_bypass_ip", b.addBypass},
		{"zeltun_clear_bypass_ips", b.clearBypass},
		{"zeltun_cleanup_stale", b.cleanup},
		{"zeltun_poll_log", b.pollLog},
		{"zeltun_get_last_error", b.lastErr},
	}
	for _, entry := range required {
		if err := entry.proc.Find(); err != nil {
			return nil, fmt.Errorf("zeltun.dll is missing the %s export: %w", entry.name, err)
		}
	}
	instance = b
	return b, nil
}

func cstr(value string) (*byte, error) {
	if strings.IndexByte(value, 0) >= 0 {
		return nil, errors.New("string contains NUL")
	}
	return windows.BytePtrFromString(value)
}

func (b *bridge) lastErrorLocked() string {
	var buf [512]byte
	r, _, _ := b.lastErr.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	runtime.KeepAlive(&buf)
	n := int32(r)
	if n <= 0 {
		return ""
	}
	if int(n) > len(buf) {
		n = int32(len(buf))
	}
	return strings.TrimRight(string(buf[:n]), "\x00")
}

func (b *bridge) checkLocked(r uintptr, action string) error {
	code := int32(r)
	if code == 0 {
		return nil
	}
	if msg := b.lastErrorLocked(); msg != "" {
		return fmt.Errorf("%s failed: %s", action, msg)
	}
	return fmt.Errorf("%s failed (code=%d)", action, code)
}

func (b *bridge) configureLocked(name, tunIP, tunGW string, mtu int) error {
	if mtu < 576 || mtu > 9000 {
		mtu = 1500
	}
	n, err := cstr(name)
	if err != nil {
		return err
	}
	ip, err := cstr(tunIP)
	if err != nil {
		return err
	}
	gw, err := cstr(tunGW)
	if err != nil {
		return err
	}
	r, _, _ := b.configure.Call(uintptr(unsafe.Pointer(n)), uintptr(unsafe.Pointer(ip)), uintptr(unsafe.Pointer(gw)), uintptr(uint32(mtu)))
	runtime.KeepAlive(n)
	runtime.KeepAlive(ip)
	runtime.KeepAlive(gw)
	return b.checkLocked(r, "zeltun_configure_adapter")
}

func (b *bridge) setDNSLocked(primary, secondary string, nrpt bool) error {
	p, err := cstr(primary)
	if err != nil {
		return err
	}
	s, err := cstr(secondary)
	if err != nil {
		return err
	}
	nrptFlag := uintptr(0)
	if nrpt {
		nrptFlag = 1
	}
	r, _, _ := b.setDNS.Call(uintptr(unsafe.Pointer(p)), uintptr(unsafe.Pointer(s)), nrptFlag)
	runtime.KeepAlive(p)
	runtime.KeepAlive(s)
	return b.checkLocked(r, "zeltun_set_dns")
}

func (b *bridge) setOptionsLocked() error {
	r, _, _ := b.setOptions.Call(uintptr(defaultOptions), uintptr(defaultMSS))
	return b.checkLocked(r, "zeltun_set_options")
}

func (b *bridge) setBehaviorLocked(blockIPv6 bool) error {
	ipv6Mode := uintptr(0)
	if !blockIPv6 {
		ipv6Mode = 1
	}
	r, _, _ := b.setBehavior.Call(ipv6Mode, 0, 120)
	return b.checkLocked(r, "zeltun_set_tun_behavior")
}

func (b *bridge) setRulesLocked(mode string, apps []string) error {
	modeByte := modeGlobal
	switch strings.ToLower(strings.TrimSpace(mode)) {
	case "include":
		modeByte = modeInclude
	case "exclude":
		modeByte = modeExclude
	}
	cleaned := make([]string, 0, len(apps))
	seen := make(map[string]struct{}, len(apps))
	for _, raw := range apps {
		app := strings.TrimSpace(raw)
		if app == "" {
			continue
		}
		key := strings.ToLower(app)
		if _, ok := seen[key]; ok {
			continue
		}
		seen[key] = struct{}{}
		cleaned = append(cleaned, app)
	}
	if modeByte != modeGlobal && len(cleaned) == 0 {
		modeByte = modeGlobal
	}
	list, err := cstr(strings.Join(cleaned, ","))
	if err != nil {
		return err
	}
	r, _, _ := b.setRules.Call(uintptr(uint8(modeByte)), uintptr(unsafe.Pointer(list)))
	runtime.KeepAlive(list)
	return b.checkLocked(r, "zeltun_set_rules")
}

func (b *bridge) addBypassLocked(ip string) error {
	value, err := cstr(strings.TrimSpace(ip))
	if err != nil {
		return err
	}
	r, _, _ := b.addBypass.Call(uintptr(unsafe.Pointer(value)))
	runtime.KeepAlive(value)
	return b.checkLocked(r, "zeltun_add_bypass_ip")
}

func (b *bridge) startLocked(socksAddr string) error {
	socks, err := cstr(socksAddr)
	if err != nil {
		return err
	}
	// 4 MiB ring is Zeltun's default and keeps memory overhead low.
	const ringBytes = 4 * 1024 * 1024
	r, _, _ := b.start.Call(uintptr(unsafe.Pointer(socks)), 0, ringBytes)
	runtime.KeepAlive(socks)
	return b.checkLocked(r, "zeltun_start")
}

// Start brings up the Zeltun Wintun engine (or replaces the running one).
func Start(opts Options) error {
	b, err := load()
	if err != nil {
		return err
	}
	b.mu.Lock()
	defer b.mu.Unlock()

	// Clean any abandoned adapter/route/NRPT state from a previous unclean exit.
	_, _, _ = b.stop.Call()

	name := opts.InterfaceName
	if name == "" {
		name = "throne-zeltun"
	}
	tunIP := opts.TunIP
	if tunIP == "" {
		tunIP = "172.19.0.1"
	}
	tunGW := opts.TunGW
	if tunGW == "" {
		tunGW = "172.19.0.2"
	}
	if cname, err := cstr(name); err == nil {
		if cgw, err := cstr(tunGW); err == nil {
			_, _, _ = b.cleanup.Call(uintptr(unsafe.Pointer(cname)), uintptr(unsafe.Pointer(cgw)))
			runtime.KeepAlive(cname)
			runtime.KeepAlive(cgw)
		}
	}

	mtu := opts.MTU
	if mtu < 576 || mtu > 9000 {
		mtu = 1500
	}
	if err := b.configureLocked(name, tunIP, tunGW, mtu); err != nil {
		return err
	}
	if err := b.setDNSLocked("1.1.1.1", "8.8.8.8", true); err != nil {
		return err
	}
	if err := b.setOptionsLocked(); err != nil {
		return err
	}
	if err := b.setBehaviorLocked(opts.BlockIPv6); err != nil {
		return err
	}
	_, _, _ = b.clearBypass.Call()
	for _, ip := range opts.BypassIPs {
		if strings.TrimSpace(ip) != "" {
			_ = b.addBypassLocked(ip)
		}
	}
	if err := b.setRulesLocked(opts.SplitMode, opts.SplitApps); err != nil {
		return err
	}
	socksAddr := strings.TrimSpace(opts.SocksAddr)
	if socksAddr == "" {
		return errors.New("Zeltun upstream SOCKS address is empty")
	}
	if err := b.startLocked(socksAddr); err != nil {
		_, _, _ = b.stop.Call()
		return err
	}
	return nil
}

// Stop tears down the tunnel if it is running. Calling it without a loaded DLL is a no-op.
func Stop() error {
	instanceMu.Lock()
	b := instance
	instanceMu.Unlock()
	if b == nil {
		return nil
	}
	b.mu.Lock()
	defer b.mu.Unlock()
	r, _, _ := b.stop.Call()
	return b.checkLocked(r, "zeltun_stop")
}

// PollLog drains one buffered Zeltun log line.
func PollLog() (uint8, string, bool) {
	instanceMu.Lock()
	b := instance
	instanceMu.Unlock()
	if b == nil {
		return 0, "", false
	}
	b.mu.Lock()
	defer b.mu.Unlock()
	var buf [1024]byte
	var level uint8
	r, _, _ := b.pollLog.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&level)))
	runtime.KeepAlive(&buf)
	runtime.KeepAlive(&level)
	n := int32(r)
	if n <= 0 {
		return 0, "", false
	}
	if int(n) > len(buf) {
		n = int32(len(buf))
	}
	return level, strings.TrimRight(string(buf[:n]), "\x00"), true
}

// LogLoop forwards buffered engine logs until ctx is done.
func LogLoop(done <-chan struct{}, emit func(string)) {
	ticker := time.NewTicker(200 * time.Millisecond)
	defer ticker.Stop()
	for {
		select {
		case <-done:
			return
		case <-ticker.C:
			for i := 0; i < 16; i++ {
				level, msg, ok := PollLog()
				if !ok {
					break
				}
				prefix := "[Zeltun]"
				switch level {
				case 1:
					prefix = "[Zeltun][Warn]"
				case 2:
					prefix = "[Zeltun][Error]"
				}
				if emit != nil {
					emit(prefix + " " + msg)
				}
			}
		}
	}
}
