// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// simAnswer is what the operator said about the SIM.
type simAnswer struct {
	Known bool `json:"known"`
	// SwappedAt is zero when the SIM never changed as far as is known.
	SwappedAt time.Time `json:"swappedAt,omitzero"`
}

// clean says that the operator answered and that no swap lies in the block window.
// A time in the future is within it: the operator's clock may run ahead.
func (a simAnswer) clean(now time.Time, window time.Duration) bool {
	return a.Known && (a.SwappedAt.IsZero() || !now.Before(a.SwappedAt.Add(window)))
}

// simStatus asks the operator once in a session (USSD-024). A failed query is no
// answer and is not kept, so that a moment's outage does not decide the session.
func (i *Identity) simStatus(ctx context.Context) simAnswer {
	i.mu.Lock()
	kept := i.state.SIM
	i.mu.Unlock()
	if kept != nil {
		return *kept
	}
	got, err := i.deps.SIM.SIMSwap(ctx, i.scope.MSISDN)
	if err != nil {
		i.warn(ctx, "the operator did not say when the SIM changed", err)
		return simAnswer{}
	}
	answer := simAnswer{Known: got.Known}
	if got.Known {
		answer.SwappedAt = got.SwappedAt
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.SIM = &answer
	return answer
}

// simSatisfies says whether the SIM counts as the factor `sim` of an exception. An
// unknown answer does when the installation accepts it everywhere or the exception
// does. Under `limits` the exception has to: a guard has no amount to reduce.
func (i *Identity) simSatisfies(ctx context.Context, e Exception) bool {
	a := i.simStatus(ctx)
	if !a.Known {
		return i.rules.unknown == unknownAllow || e.AcceptUnknownSIM
	}
	return a.clean(i.deps.Now(), i.rules.block)
}

// SIMUnknown says that the operator was asked in this session and gives no
// answer. It is false when nobody asked yet and when the query failed: an
// exception that accepts an unknown answer must not cover a question that was
// not put (USSD-026).
func (i *Identity) SIMUnknown() bool {
	i.mu.Lock()
	defer i.mu.Unlock()
	return i.state.SIM != nil && !i.state.SIM.Known
}

func simSwapped() error {
	return plxerr.New(plxerr.SIMRecentlySwapped, "the SIM of the number changed within the block window")
}

func simUnknown() error {
	return plxerr.New(plxerr.SIMSwapUnknown, "the operator does not say when the SIM changed, and the app does not run this action without")
}
