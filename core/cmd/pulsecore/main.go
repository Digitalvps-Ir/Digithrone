package main

import (
	"ThroneCore/internal/boxmain"
	_ "ThroneCore/internal/distro/all"
	"ThroneCore/internal/xray"
	"encoding/json"
	"fmt"
	"io"
	"os"
)

func main() {
	defer func() { recover() }()
	var req struct {
		Engine string
		Config json.RawMessage
	}
	d := json.NewDecoder(os.Stdin)
	if d.Decode(&req) != nil {
		return
	}
	switch req.Engine {
	case "xray":
		inst, e := xray.StartInstance(string(req.Config), xray.Preparer(nil, "", nil))
		if e != nil {
			return
		}
		defer inst.Close()
	case "box":
		inst, cancel, e := boxmain.Create(req.Config, nil)
		if e != nil {
			return
		}
		defer cancel()
		defer inst.Close()
	default:
		return
	}
	fmt.Println("READY")
	io.Copy(io.Discard, os.Stdin)
}
