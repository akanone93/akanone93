// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package people

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// held is a registry with one exception.
type held struct {
	Registry

	all []registry.ActiveException
	err error
}

func (h held) Exceptions(context.Context, string, string) ([]registry.ActiveException, error) {
	return h.all, h.err
}

func (h held) SealingKey(context.Context, string, string) (registry.SealingKey, error) {
	return registry.SealingKey{}, h.err
}

// Verifies: USSD-026.
//
// An exception reaches the rules of an identity with everything that bounds it.
func TestExceptionsKeepTheirBounds_USSD_026(t *testing.T) {
	t.Parallel()
	until := time.Date(2027, 1, 1, 0, 0, 0, 0, time.UTC)
	r := registered{from: held{all: []registry.ActiveException{{
		ID: "e-1", Channel: "ussd", Guards: []string{"sim"}, Factors: []registry.Factor{"pin", "inapp"}, AcceptUnknownSIMSwap: true, ExpiresAt: until,
	}}}}
	got, err := r.Exceptions(t.Context(), session.App{})
	if err != nil || len(got) != 1 {
		t.Fatalf("%d, %v", len(got), err)
	}
	e := got[0]
	if e.ID != "e-1" || e.Channel != "ussd" || len(e.Guards) != 1 || len(e.Factors) != 2 || e.Factors[1] != "inapp" || !e.AcceptUnknownSIM || !e.ExpiresAt.Equal(until) {
		t.Errorf("%+v", e)
	}
	r.from = held{err: errors.New("away")}
	if _, err := r.Exceptions(t.Context(), session.App{}); err == nil {
		t.Error("an unreadable registry gave exceptions")
	}
	if _, err := r.SealingKey(t.Context(), session.App{}); err == nil {
		t.Error("an unreadable registry gave a key")
	}
}

// Verifies: USSD-025.
//
// A risk limit keeps every bound the release sets.
func TestRiskLimitKeepsItsBounds_USSD_025(t *testing.T) {
	t.Parallel()
	got := riskLimit(textrt.RiskLimit{
		DataSource: "payments", Operation: "pay", Currency: "ETB", MaxAmount: "500", PerDay: 2, MaxAmountUnverifiedSIM: "50", InAppApproval: true,
	})
	want := session.RiskLimit{
		DataSource: "payments", Operation: "pay", Currency: "ETB", MaxAmount: "500", PerDay: 2, MaxAmountUnverifiedSIM: "50", InAppApproval: true,
	}
	if got != want {
		t.Errorf("%+v", got)
	}
}

// Verifies: USSD-025.
//
// An operator that cannot be asked does not say, and a question that failed
// stays an error.
func TestOperatorThatDoesNotSay_USSD_025(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		err   error
		fails bool
	}{
		"answers":      {},
		"cannot be":    {err: plxerr.New(plxerr.AdapterCapabilityMissing, "no")},
		"does not now": {err: errors.New("away"), fails: true},
	} {
		o := operator{adapter: "a-1", ask: func(_ context.Context, id, msisdn string) (adapter.SIMSwap, error) {
			if id != "a-1" || msisdn != "+1" {
				t.Errorf("asked %s about %s", id, msisdn)
			}
			return adapter.SIMSwap{Known: c.err == nil}, c.err
		}}
		got, err := o.SIMSwap(t.Context(), "+1")
		if (err != nil) != c.fails || got.Known != (c.err == nil) {
			t.Errorf("%s: %t, %v", name, got.Known, err)
		}
	}
}
