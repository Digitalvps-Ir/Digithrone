package apppaths

import (
	"encoding/json"
	"strings"
	"testing"
)

const config = `{"inbounds":[{"type":"tun","tag":"tun-in"}],"outbounds":[{"type":"direct","tag":"digithrone-uplink-direct-0","bind_interface":"LAN"}],"route":{"rules":[{"process_name":["game.exe"],"outbound":"digithrone-uplink-direct-0"}]},"dns":{"servers":[{"type":"local"}],"rules":[{"action":"reject"}]}}`

func TestSwitch(t *testing.T) {
	p := Plan{Rows: []Row{{Primary: "LAN", Backup: "Wi-Fi", App: "game.exe", DNS: "192.0.2.53"}}, IPv4: true}
	data, err := p.Apply([]byte(config))
	if err != nil {
		t.Fatal(err)
	}
	var doc object
	if json.Unmarshal(data, &doc) != nil {
		t.Fatal("invalid config")
	}
	outs := doc["outbounds"].([]any)
	dns := doc["dns"].(object)
	rules := dns["rules"].([]any)
	if len(outs) != 3 || outs[2].(object)["type"] != "digithrone-bound" || outs[0].(object)["default"] != member(0, false) || outs[2].(object)["bind_interface"] != "Wi-Fi" || dns["servers"].([]any)[1].(object)["detour"] != tag(0) || len(rules) != 3 || rules[0].(object)["action"] != "predefined" || rules[2].(object)["action"] != "reject" {
		t.Fatal("incorrect routing")
	}
	for _, v := range []string{"game.exe", "tun-in", "LAN", tag(0)} {
		if _, err = p.Apply([]byte(strings.Replace(config, v, "unknown", 1))); err == nil {
			t.Errorf("accepted mismatch %s", v)
		}
	}
	p.Rows[0].Secondary = true
	if _, err = p.Apply([]byte(strings.Replace(config, "LAN", "Wi-Fi", 1))); err != nil {
		t.Fatal("backup startup", err)
	}
	p.Rows[0].Secondary = false
	p.Rows[0].DNS = "127.0.0.1"
	if _, err = p.Apply([]byte(config)); err == nil {
		t.Fatal("accepted loopback")
	}
}
