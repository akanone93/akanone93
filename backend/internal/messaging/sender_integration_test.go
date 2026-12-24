// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// noKeys cannot open anything, as when the signing backend is away.
type noKeys struct{ messaging.Keys }

func (noKeys) OpenMessageKey(context.Context, string, string, string) ([]byte, error) {
	return nil, errors.New("the signing backend is away")
}

// Verifies: CHN-030, USSD-030.
//
// A message is metered with its segments when the operator took it.
func TestSegmentsAreMetered_CHN_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.send("metered")
	segments := 0
	s, err := messaging.NewSender(messaging.SenderOptions{
		DB: w.DB, Keys: w.keys, Adapters: w.operator, Now: w.Clock,
		Sent: func(at messaging.Scope, n int) {
			if at.Organization != w.Org || at.App != w.App || at.Environment != w.Envs["production"] {
				t.Errorf("the message was metered for %+v", at)
			}
			segments += n
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	for range 2 {
		if _, err := s.Pass(w.ctx); err != nil {
			t.Fatal(err)
		}
	}
	if segments != 1 {
		t.Errorf("%d segments were metered, want 1", segments)
	}
}

// Verifies: USSD-030.
// A message whose key cannot be opened for now is tried again, not dropped,
// and the operator never sees it.
func TestKeyOutage_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	id := w.send("outage")
	s, err := messaging.NewSender(messaging.SenderOptions{DB: w.DB, Keys: noKeys{w.keys}, Adapters: w.operator, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := s.Pass(w.ctx); err != nil {
		t.Fatal(err)
	}
	if got := w.row(id); got.State != messaging.StateQueued || got.Reason != "not-sent" || !got.Body || w.operator.calls != 0 {
		t.Errorf("during the outage the message is %+v after %d calls", got, w.operator.calls)
	}
}

// Verifies: USSD-030.
// A started sender sends what waits, cannot be started twice, and is done
// when it has stopped.
func TestStartStop_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	if err := w.sender.Stop(w.ctx); err != nil {
		t.Fatalf("a stop before the start: %v", err)
	}
	id := w.send("running")
	ctx, cancel := context.WithCancel(w.ctx)
	if err := w.sender.Start(ctx); err != nil {
		t.Fatal(err)
	}
	// The end of the start's context does not stop the sender; Stop does.
	cancel()
	if err := w.sender.Start(w.ctx); err == nil {
		t.Error("the sender was started twice")
	}
	for deadline := time.Now().Add(10 * time.Second); w.row(id).State != messaging.StateSent; time.Sleep(10 * time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("the message is %+v", w.row(id))
		}
	}
	if err := w.sender.Stop(w.ctx); err != nil {
		t.Fatal(err)
	}
	if n := len(w.operator.Messages()); n != 1 {
		t.Errorf("%d messages were sent", n)
	}
}

// Verifies: USSD-030.
// A report for no message is refused so that the operator reports again, one
// over no connection is an error, and a reason that could quote a number is
// not stored.
func TestReportRefusals_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	id := w.send("reported")
	w.pass()
	sent := w.row(id)
	failed := adapter.DeliveryReport{ProviderID: sent.ProviderID, State: adapter.DeliveryFailed, Reason: "no:" + ownNumber}
	for name, connection := range map[string]string{"another connection": w.NewID(t), "no connection": "operator"} {
		if err := w.sender.Report(w.ctx, connection, failed); err == nil {
			t.Errorf("a report over %s was taken", name)
		}
	}
	err := w.sender.Report(w.ctx, w.adapter, adapter.DeliveryReport{ProviderID: "unknown", State: adapter.DeliveryDelivered})
	if code, _ := plxerr.CodeOf(err); code != plxerr.ResourceNotFound {
		t.Errorf("a report of an unknown message: %v", err)
	}
	if got := w.row(id); got != sent {
		t.Errorf("a refused report changed the message to %+v", got)
	}
	if err := w.sender.Report(w.ctx, w.adapter, failed); err != nil {
		t.Fatal(err)
	}
	if got := w.row(id); got.State != messaging.StateFailed || got.Reason != "" {
		t.Errorf("after the report the message is %+v", got)
	}
}
