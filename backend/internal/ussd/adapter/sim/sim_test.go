// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sim_test

import (
	"context"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
)

type client struct {
	a  *sim.Adapter
	id string
}

func (*client) Supports(adapter.EventKind) bool { return true }

func (c *client) Do(t *testing.T, s adaptertest.Step) adapter.Reply {
	t.Helper()
	ctx := context.Background()
	var (
		reply adapter.Reply
		err   error
	)
	switch s.Kind {
	case adapter.EventBegin:
		c.id, reply, err = c.a.Dial(ctx, adaptertest.MSISDN, adaptertest.Code)
	case adapter.EventContinue:
		reply, err = c.a.Send(ctx, c.id, s.Replies[len(s.Replies)-1])
	case adapter.EventEnd:
		err = c.a.Hang(ctx, c.id)
		reply = adapter.Reply{}
	case adapter.EventAbort:
		err = c.a.Abort(ctx, c.id)
	}
	if err != nil {
		t.Fatal(err)
	}
	return reply
}

// The simulator passes the contract of every adapter.
//
// Verifies: USSD-002.
func TestContract_USSD_002(t *testing.T) {
	t.Parallel()
	adaptertest.Run(t, func(_ *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		a := sim.New(adapter.Config{ID: "sim"})
		a.Attach(h)
		return a, &client{a: a}
	})
}

// The simulator records what is sent and answers what it was told to.
//
// Verifies: USSD-006.
func TestOperator_USSD_006(t *testing.T) {
	t.Parallel()
	now := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
	a := sim.New(adapter.Config{ID: "sim", Now: func() time.Time { return now }})
	ctx := context.Background()
	if a.Ready() == nil {
		t.Error("ready without a handler")
	}
	if _, _, err := a.Dial(ctx, adaptertest.MSISDN, adaptertest.Code); err == nil {
		t.Error("dialled without a handler")
	}
	if a.Report(ctx, "1", adapter.DeliveryDelivered) == nil {
		t.Error("reported without a handler")
	}
	h := &adaptertest.Handler{}
	a.Attach(h)
	if a.Ready() != nil || a.Limits() != (adapter.Limits{}) {
		t.Error("not ready")
	}
	if _, err := a.Send(ctx, "none", "1"); err == nil {
		t.Error("answered a session that does not exist")
	}
	id, err := a.Push(ctx, adapter.Push{MSISDN: adaptertest.MSISDN, Reply: true})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := a.Send(ctx, id, "1"); err != nil {
		t.Error(err)
	}
	once, _ := a.Push(ctx, adapter.Push{MSISDN: adaptertest.MSISDN})
	if _, err := a.Send(ctx, once, "1"); err == nil {
		t.Error("answered a push that takes no reply")
	}
	providerID, _ := a.SendSMS(ctx, adapter.SMS{ID: "m"})
	if err := a.Report(ctx, providerID, adapter.DeliveryDelivered); err != nil {
		t.Fatal(err)
	}
	if len(a.Pushes()) != 2 || len(a.Messages()) != 1 || len(h.Deliveries()) != 1 || !h.Deliveries()[0].At.Equal(now) {
		t.Error("not recorded")
	}
	a.SetSIMSwap(adaptertest.MSISDN, adapter.SIMSwap{Known: true, SwappedAt: now})
	if s, _ := a.SIMSwap(ctx, adaptertest.MSISDN); !s.Known || !s.SwappedAt.Equal(now) {
		t.Error("swap not answered")
	}
	a.SetDelay(time.Millisecond)
	if _, err := a.Send(ctx, id, "2"); err != nil {
		t.Error(err)
	}
	a.SetDelay(time.Hour)
	short, cancel := context.WithTimeout(ctx, time.Millisecond)
	defer cancel()
	if _, err := a.Send(short, id, "3"); err == nil {
		t.Error("the deadline was not kept")
	}
}

func TestRun(t *testing.T) {
	t.Parallel()
	a := sim.New(adapter.Config{})
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if err := a.Run(ctx, &adaptertest.Handler{}); err != nil || a.Ready() == nil {
		t.Errorf("run: %v", err)
	}
}
