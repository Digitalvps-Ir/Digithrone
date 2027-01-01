package boxmain

import (
	"context"
	"errors"
	"fmt"
	"net"
	"runtime"
	"sort"
	"strings"
	"sync"

	"github.com/sagernet/sing-box/adapter"
	"github.com/sagernet/sing-box/adapter/outbound"
	"github.com/sagernet/sing-box/include"
	"github.com/sagernet/sing-box/log"
	"github.com/sagernet/sing-box/option"
	"github.com/sagernet/sing-box/protocol/direct"
	"github.com/sagernet/sing-box/route"
	"github.com/sagernet/sing/service"
)

// ResetNetwork closes every socket in the default connection manager when
// Windows reports a default-route change. A pinned adapter has its own
// lifetime. Only discard its connections if its own link or addresses change.
type boundDirect struct {
	*direct.Outbound
	connections    *route.ConnectionManager
	mu             sync.Mutex
	name, previous string
}

func adapterState(name string) string {
	device, err := net.InterfaceByName(name)
	if err != nil || device.Flags&net.FlagUp == 0 {
		return ""
	}
	addresses, err := device.Addrs()
	if err != nil || len(addresses) == 0 {
		return ""
	}
	values := make([]string, 0, len(addresses))
	for _, addr := range addresses {
		values = append(values, addr.String())
	}
	sort.Strings(values)
	return fmt.Sprint(device.Index, "/", device.HardwareAddr, "/", strings.Join(values, ","))
}
func (b *boundDirect) Start(stage adapter.StartStage, scope *adapter.Scope) error {
	if err := b.connections.Start(stage, scope); err != nil {
		return err
	}
	return b.Outbound.Start(stage, scope)
}
func (b *boundDirect) InterfaceUpdated(ctx context.Context) {
	b.Outbound.InterfaceUpdated(ctx)
	b.mu.Lock()
	state := adapterState(b.name)
	reset := state == "" || state != b.previous
	b.previous = state
	b.mu.Unlock()
	if reset {
		b.connections.CloseAll()
	}
}
func newBoundDirect(ctx context.Context, router adapter.Router, logger log.ContextLogger, tag string, opts option.DirectOutboundOptions) (adapter.Outbound, error) {
	if opts.BindInterface == "" || !strings.HasPrefix(tag, "digithrone-uplink-direct-") {
		return nil, errors.New("invalid bound app route")
	}
	manager := route.NewConnectionManager(ctx, logger)
	scoped := service.ContextWith[adapter.ConnectionManager](service.ExtendContext(ctx), manager)
	base, err := direct.NewOutbound(scoped, router, logger, tag, opts)
	if err != nil {
		return nil, err
	}
	raw, ok := base.(*direct.Outbound)
	if !ok {
		return nil, errors.New("unexpected direct outbound")
	}
	return &boundDirect{Outbound: raw, connections: manager, name: opts.BindInterface, previous: adapterState(opts.BindInterface)}, nil
}
func outboundRegistry() *outbound.Registry {
	r := include.OutboundRegistry()
	if runtime.GOOS == "windows" {
		outbound.Register[option.DirectOutboundOptions](r, "digithrone-bound", newBoundDirect)
	}
	return r
}
