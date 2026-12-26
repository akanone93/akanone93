// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp_test

import (
	"context"
	"log/slog"
	"net"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp/smpptest"
)

const (
	systemID = "plux"
	password = "s3cretpw"
	number   = "251911234567"
)

// logs collects what the adapter logs, to check that it names no secret.
type logs struct {
	mu sync.Mutex
	b  strings.Builder
}

func (l *logs) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.Write(p)
}

func (l *logs) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.String()
}

type rig struct {
	t      *testing.T
	server *smpptest.Server
	a      *smpp.Adapter
	h      adapter.Handler
	logs   *logs
	stop   func()
}

func params(port int) smpp.Params {
	ops := smpp.DefaultOps()
	ops.End, ops.Abort = 32, 33
	return smpp.Params{
		Dial: (&net.Dialer{}).DialContext, Host: "127.0.0.1", Port: port, SystemID: systemID, Password: password, TON: 1, NPI: 1,
		Ops: ops, DCSUCS2: 8, Country: "ET", Window: 4,
		ReplyTimeout: 2 * time.Second, ReconnectMin: 5 * time.Millisecond, ReconnectMax: 40 * time.Millisecond,
		Capabilities: adapter.CapabilityPush | adapter.CapabilitySMS | adapter.CapabilityDeliveryReports,
	}
}

// start runs an adapter against a new operator until the test ends.
func start(t *testing.T, h adapter.Handler, edit func(*smpp.Params)) *rig {
	t.Helper()
	server, err := smpptest.Start(systemID, password, nil)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	p := params(server.Port())
	if edit != nil {
		edit(&p)
	}
	l := &logs{}
	a, err := smpp.New(adapter.Config{ID: "et", Logger: slog.New(slog.NewTextHandler(l, nil))}, p, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() { done <- a.Run(ctx, h) }()
	var once sync.Once
	r := &rig{t: t, server: server, a: a, h: h, logs: l}
	r.stop = func() {
		once.Do(func() {
			cancel()
			select {
			case err := <-done:
				if err != nil {
					t.Errorf("Run: %v", err)
				}
			case <-time.After(10 * time.Second):
				t.Error("Run did not return")
			}
			if s := l.String(); strings.Contains(s, password) || strings.Contains(s, number) {
				t.Error("the log holds a secret or a number")
			}
		})
	}
	t.Cleanup(r.stop)
	return r
}

func (r *rig) ready() {
	r.t.Helper()
	eventually(r.t, func() bool { return r.a.Ready() == nil })
}

func eventually(t *testing.T, ok func() bool) {
	t.Helper()
	for end := time.Now().Add(5 * time.Second); !ok(); time.Sleep(2 * time.Millisecond) {
		if time.Now().After(end) {
			t.Fatal("it did not happen")
		}
	}
}

func receive(t *testing.T, c <-chan *smpp.PDU) *smpp.PDU {
	t.Helper()
	select {
	case p := <-c:
		return p
	case <-time.After(5 * time.Second):
		t.Fatal("nothing arrived")
		return nil
	}
}

// ussd is a deliver_sm of a session.
func ussd(op byte, session, seq byte, text string) *smpp.PDU {
	return &smpp.PDU{
		ID: smpp.DeliverSM, Source: smpp.Address{TON: 1, NPI: 1, Addr: number}, Dest: smpp.Address{Addr: "847"},
		ShortMessage: []byte(text),
		TLVs: []smpp.TLV{
			{Tag: smpp.TagUSSDServiceOp, Value: []byte{op}},
			{Tag: smpp.TagITSSessionInfo, Value: []byte{session, seq << 1}},
		},
	}
}

func (r *rig) send(p *smpp.PDU) *smpp.PDU {
	r.t.Helper()
	if _, err := r.server.Send(p); err != nil {
		r.t.Fatal(err)
	}
	return receive(r.t, r.server.Responses)
}

// step sends a message of a session and returns the screen submitted for it.
func (r *rig) step(p *smpp.PDU) *smpp.PDU {
	r.t.Helper()
	if resp := r.send(p); resp.Status != smpp.StatusOK {
		r.t.Fatalf("status %#x", resp.Status)
	}
	return receive(r.t, r.server.Submits)
}

func tlv(p *smpp.PDU, tag smpp.Tag) []byte {
	v, _ := p.TLV(tag)
	return v
}

// client speaks to the adapter as the operator does.
type client struct {
	r    *rig
	seq  byte
	last *smpp.PDU
}

func (c *client) Supports(adapter.EventKind) bool { return true }

func (c *client) Do(t *testing.T, s adaptertest.Step) adapter.Reply {
	t.Helper()
	p := c.last
	if !s.Repeat {
		c.seq++
		op := map[adapter.EventKind]byte{adapter.EventBegin: 1, adapter.EventContinue: 18, adapter.EventEnd: 32, adapter.EventAbort: 33}[s.Kind]
		text := adaptertest.Code
		if len(s.Replies) > 0 {
			text = s.Replies[len(s.Replies)-1]
		}
		p = ussd(op, 7, c.seq, text)
		if s.Unknown {
			p.TLVs = append(p.TLVs, smpp.TLV{Tag: 0x1400, Value: []byte("new")})
		}
		c.last = p
	}
	if s.Kind == adapter.EventEnd || s.Kind == adapter.EventAbort {
		c.r.send(p)
		eventually(t, func() bool { return len(c.r.h.(*adaptertest.Handler).Events()) == 2 })
		return adapter.Reply{}
	}
	out := c.r.step(p)
	op := tlv(out, smpp.TagUSSDServiceOp)
	return adapter.Reply{Text: string(out.ShortMessage), End: len(op) == 1 && op[0] == smpp.OpPSSRResponse}
}

// Verifies: USSD-002.
func TestContract_USSD_002(t *testing.T) {
	t.Parallel()
	adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		r := start(t, h, nil)
		r.ready()
		return r.a, &client{r: r}
	})
}

// Both operators' SMPP profiles work with what an administrator must fill in.
//
// Verifies: USSD-008.
func TestContract_profiles_USSD_008(t *testing.T) {
	t.Parallel()
	for _, id := range []string{"ethio-telecom-smpp", "safaricom-et-smpp"} {
		t.Run(id, func(t *testing.T) {
			t.Parallel()
			adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
				r := start(t, h, profileParams(t, id))
				r.ready()
				return r.a, &client{r: r}
			})
		})
	}
}

// The Ethio Telecom profile passes the contract suite over SMPP; its HTTP
// half is in the httpgw package.
//
// Verifies: USSD-007.
func TestContract_EthioTelecomSMPP_USSD_007(t *testing.T) {
	t.Parallel()
	adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		r := start(t, h, profileParams(t, "ethio-telecom-smpp"))
		r.ready()
		return r.a, &client{r: r}
	})
}

// profileParams sets an adapter up as an administrator would with profile id.
func profileParams(t *testing.T, id string) func(*smpp.Params) {
	return func(p *smpp.Params) {
		t.Helper()
		prof, err := profile.Lookup(id)
		if err != nil {
			t.Fatal(err)
		}
		values := map[string]string{
			"host": p.Host, "port": strconv.Itoa(p.Port), "systemId": systemID, "opEnd": "32", "opAbort": "33",
			"replyTimeout": "2s",
		}
		secrets := map[string]string{"password": password}
		if err := profile.Validate(prof, values, secrets); err != nil {
			t.Fatal(err)
		}
		got, err := smpp.ParamsFromProfile(prof, values, secrets)
		if err != nil {
			t.Fatal(err)
		}
		got.Dial = p.Dial
		got.ReconnectMin, got.ReconnectMax = p.ReconnectMin, p.ReconnectMax
		*p = got
	}
}
