// Package apppaths activates per-process routes in a DigiThrone TUN session.
package apppaths

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"net/netip"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"
)

type Row struct {
	Primary, Backup, App, DNS string
	Secondary                 bool
}
type Plan struct {
	Rows  []Row
	Port  int
	Nonce string
	IPv4  bool
}
type object = map[string]any

var invalid = errors.New("invalid DigiThrone adapter plan")

func Load(raw []byte) ([]byte, *Plan, error) {
	if runtime.GOOS != "windows" || !bytes.Contains(raw, []byte("digithrone-uplink-direct-")) {
		return raw, nil, nil
	}
	cwd, e := os.Getwd()
	if e != nil || filepath.Base(cwd) != "config" || !strings.HasPrefix(filepath.Base(filepath.Dir(cwd)), "session-") {
		return raw, nil, nil
	}
	path := filepath.Join(cwd, "digithrone-paths.json")
	info, e := os.Lstat(path)
	if os.IsNotExist(e) {
		return raw, nil, nil
	}
	if e != nil || !info.Mode().IsRegular() || info.Size() > 524288 {
		return nil, nil, invalid
	}
	data, e := os.ReadFile(path)
	var p Plan
	if e != nil || json.Unmarshal(data, &p) != nil || len(p.Nonce) != 64 || p.Port < 1024 || p.Port > 65535 {
		return nil, nil, invalid
	}
	result, e := p.Apply(raw)
	return result, &p, e
}

func tag(i int) string { return fmt.Sprintf("digithrone-uplink-direct-%d", i) }
func member(i int, backup bool) string {
	if backup {
		return tag(i) + "-backup"
	}
	return tag(i) + "-primary"
}

func (p *Plan) Apply(raw []byte) ([]byte, error) {
	var doc object
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	if dec.Decode(&doc) != nil || len(p.Rows) < 1 || len(p.Rows) > 128 {
		return nil, invalid
	}
	route, _ := doc["route"].(object)
	rules, _ := route["rules"].([]any)
	outs, _ := doc["outbounds"].([]any)
	dns, _ := doc["dns"].(object)
	servers, _ := dns["servers"].([]any)
	var first []any
	tun := false
	ins, _ := doc["inbounds"].([]any)
	for _, v := range ins {
		o, _ := v.(object)
		if o["type"] == "tun" && o["tag"] == "tun-in" {
			tun = true
		}
	}
	if !tun {
		return nil, invalid
	}
	for i, row := range p.Rows {
		key := "process_name"
		if strings.ContainsAny(row.App, "/\\") {
			key = "process_path"
		}
		found := false
		for _, r := range rules {
			o, _ := r.(object)
			procs, _ := o[key].([]any)
			if o["outbound"] == tag(i) && len(procs) == 1 && procs[0] == row.App {
				found = true
				break
			}
		}
		if !found || row.App == "" || row.Primary == "" || row.Primary == row.Backup {
			return nil, invalid
		}
		selected := row.Primary
		if row.Secondary {
			selected = row.Backup
		}
		matched := false
		for j, v := range outs {
			o, _ := v.(object)
			if o["tag"] != tag(i) {
				continue
			}
			if matched || selected == "" || o["type"] != "direct" || o["bind_interface"] != selected {
				return nil, invalid
			}
			matched = true
			if row.Backup == "" {
				o["type"] = "digithrone-bound"
			} else {
				// Only replace the dedicated direct outbound generated for this rule.
				if len(o) != 3 {
					return nil, invalid
				}
				outs[j] = object{"type": "selector", "tag": tag(i), "outbounds": []string{member(i, false), member(i, true)}, "default": member(i, row.Secondary), "interrupt_exist_connections": false}
				outs = append(outs, object{"type": "digithrone-bound", "tag": member(i, false), "bind_interface": row.Primary}, object{"type": "digithrone-bound", "tag": member(i, true), "bind_interface": row.Backup})
			}
		}
		if !matched {
			return nil, invalid
		}
		if row.DNS != "" {
			ip, e := netip.ParseAddr(row.DNS)
			if e != nil || !ip.Is4() || !ip.IsGlobalUnicast() || len(servers) == 0 {
				return nil, invalid
			}
			dnsTag := tag(i) + "-resolver"
			servers = append(servers, object{"tag": dnsTag, "type": "udp", "server": row.DNS, "detour": tag(i)})
			if p.IPv4 {
				first = append(first, object{key: []string{row.App}, "query_type": []string{"AAAA"}, "action": "predefined"})
			}
			first = append(first, object{key: []string{row.App}, "action": "route", "server": dnsTag, "disable_cache": true})
		}
	}
	doc["outbounds"] = outs
	if len(first) > 0 {
		current, _ := dns["rules"].([]any)
		dns["servers"] = servers
		dns["rules"] = append(first, current...)
	}
	return json.Marshal(doc)
}

// The core only dials the local session owner. Commands can choose between
// two predeclared adapters per row, with no facility for arbitrary routes.
type Selector interface{ SelectOutbound(string) bool }

func (p *Plan) Serve(ctx context.Context, lookup func(string) Selector) {
	selectors := make([]Selector, len(p.Rows))
	for i, r := range p.Rows {
		if r.Backup != "" {
			selectors[i] = lookup(tag(i))
			if selectors[i] == nil || !selectors[i].SelectOutbound(member(i, r.Secondary)) {
				return
			}
		}
	}
	conn, e := net.DialTimeout("tcp4", fmt.Sprintf("127.0.0.1:%d", p.Port), 3*time.Second)
	if e != nil {
		return
	}
	defer conn.Close()
	stop := context.AfterFunc(ctx, func() { conn.Close() })
	defer stop()
	if _, e = fmt.Fprintln(conn, p.Nonce); e != nil {
		return
	}
	reader := bufio.NewReaderSize(conn, 256)
	for {
		line, err := reader.ReadSlice('\n')
		if err != nil || len(line) != len(selectors)+1 {
			return
		}
		for i, s := range selectors {
			if line[i] != '0' && (line[i] != '1' || s == nil) {
				return
			}
		}
		for i, s := range selectors {
			if s != nil && !s.SelectOutbound(member(i, line[i] == '1')) {
				return
			}
		}
		if _, e = conn.Write(line); e != nil {
			return
		}
	}
}
