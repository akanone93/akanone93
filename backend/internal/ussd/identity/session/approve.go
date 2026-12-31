// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// RiskLimit lets one sensitive operation run on the channel, within limits
// (USSD-025). Amounts are decimal text in the currency.
type RiskLimit struct {
	DataSource, Operation string
	Currency              string
	MaxAmount             string
	// PerDay is how often a person may do it in one UTC day.
	PerDay int64
	// MaxAmountUnverifiedSIM and PerDayUnverifiedSIM apply when the operator gives
	// no SIM-swap answer and ussdSimSwapUnknown is `limits`. Without the amount the
	// operation is refused then; without the count PerDay stays.
	MaxAmountUnverifiedSIM string
	PerDayUnverifiedSIM    int64
	// InAppApproval asks for the person's approval in the registered app as well
	// (USSD-028).
	InAppApproval bool
}

// DetailLimit of PLX-6310 says which limit: "operation", "currency", "amount" or
// "day".
const DetailLimit = "limit"

func overLimit(which, message string) error {
	return &plxerr.Error{Code: plxerr.RiskLimitExceeded, Message: message, Details: map[string]string{DetailLimit: which}}
}

// Approve has the institution check a PIN together with what the person was shown,
// after everything that could refuse the action (USSD-024 to USSD-027). The
// approval's Signature is the institution's signed statement as JSON, a
// delegate.WireApproval, which the gateway verifies.
//
// The action counts against the day's limit from here on. When it did not happen
// after all, the caller says so with Withdraw.
func (i *Identity) Approve(ctx context.Context, t textrt.Transaction, secret string) (textrt.Approval, error) {
	a := Action{
		Subject:     Subject{DataSource: t.DataSource, Operation: t.Operation},
		SummaryHash: delegate.SummaryHash(t.Summary), Summary: t.Summary, asked: &inAppAnswer{},
	}
	var shown money
	if json.Unmarshal(t.Summary, &shown) != nil {
		shown = money{unreadable: true}
	}
	return i.audited(ctx, a, []money{shown}, func(ctx context.Context, used []Exception) (textrt.Approval, error) {
		return i.confirm(ctx, a, t, secret, used)
	})
}

// money is an amount as text and its currency.
type money struct {
	Amount   string `json:"amount"`
	Currency string `json:"currency"`
	// unreadable says that what the person was shown names no amount.
	unreadable bool
}

// confirming has the secret checked once nothing else refuses the action.
type confirming func(ctx context.Context, used []Exception) (textrt.Approval, error)

// audited approves an action and records one that is refused.
func (i *Identity) audited(ctx context.Context, a Action, amounts []money, how confirming) (textrt.Approval, error) {
	out, err := i.approve(ctx, a, amounts, how)
	if err != nil {
		if e := i.record(ctx, EventActionRefused, a.name()+": "+codeOf(err)); e != nil {
			return textrt.Approval{}, e
		}
		return textrt.Approval{}, a.asked.explain(err)
	}
	return out, nil
}

func (i *Identity) approve(ctx context.Context, a Action, amounts []money, how confirming) (textrt.Approval, error) {
	reduced, used, err := i.gate(ctx, a)
	if err != nil {
		return textrt.Approval{}, err
	}
	perDay, err := i.withinLimits(ctx, a, amounts, reduced)
	if err != nil {
		return textrt.Approval{}, err
	}
	r, err := i.reserve(ctx, a, perDay)
	if err != nil {
		return textrt.Approval{}, err
	}
	out, err := how(ctx, used)
	if err != nil {
		i.giveBackQuietly(ctx, r)
		return textrt.Approval{}, err
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	if out.ChallengeID != "" {
		i.reserved[out.ChallengeID] = r
	}
	return out, nil
}

// gate applies the SIM-swap rule and the channel's need for an exception. reduced
// says that the smaller limits apply. The exceptions it returns are used only once
// the PIN was right.
func (i *Identity) gate(ctx context.Context, a Action) (reduced bool, used []Exception, err error) {
	sim := i.simStatus(ctx)
	if sim.Known && !sim.clean(i.deps.Now(), i.rules.block) {
		return false, nil, simSwapped()
	}
	if !sim.Known && i.rules.unknown == unknownDeny {
		e, err := i.cover(ctx, demand{Action: a, pinFollows: true, unknownSIM: true})
		code, _ := plxerr.CodeOf(err)
		switch {
		case code == plxerr.ChannelNotAllowed:
			return false, nil, simUnknown()
		case err != nil:
			return false, nil, err
		}
		return false, []Exception{e}, nil
	}
	if i.rules.exceptionOnly {
		e, err := i.cover(ctx, demand{Action: a, pinFollows: true})
		if err != nil {
			return false, nil, err
		}
		used = append(used, e)
	}
	return !sim.Known && i.rules.unknown == unknownLimits, used, nil
}

// withinLimits compares the amounts with the app's limits and returns how often the
// operation may run in a day.
func (i *Identity) withinLimits(ctx context.Context, a Action, amounts []money, reduced bool) (int64, error) {
	all, err := i.deps.Registry.RiskLimits(ctx, i.scope.app())
	if err != nil {
		return 0, fmt.Errorf("session: read the risk limits: %w", err)
	}
	all = slices.DeleteFunc(slices.Clone(all), func(l RiskLimit) bool {
		return l.DataSource != a.DataSource || l.Operation != a.Operation
	})
	if len(all) == 0 {
		return 0, overLimit("operation", "the app does not let this operation run on the channel")
	}
	if len(amounts) == 0 {
		// A content without an amount: every limit of the operation counts.
		for _, l := range all {
			amounts = append(amounts, money{Amount: "0", Currency: l.Currency})
		}
	}
	perDay, inApp := int64(math.MaxInt64), i.rules.inApp
	for _, m := range amounts {
		limit, times, err := limitOf(all, m, reduced)
		if err != nil {
			return 0, err
		}
		perDay, inApp = min(perDay, times), inApp || limit.InAppApproval
	}
	if !inApp {
		return perDay, nil
	}
	ok, err := i.approvedInApp(ctx, a)
	if err == nil && !ok {
		err = factorsMissing(a.Subject, FactorInApp)
	}
	return perDay, err
}

// limitOf returns the limit an amount is within and how often it allows the
// operation in a day; reduced takes the figures of an unverified SIM.
func limitOf(all []RiskLimit, m money, reduced bool) (RiskLimit, int64, error) {
	if m.unreadable {
		return RiskLimit{}, 0, overLimit("amount", "the transaction does not say its amount")
	}
	at := slices.IndexFunc(all, func(l RiskLimit) bool { return l.Currency == m.Currency })
	if at < 0 {
		return RiskLimit{}, 0, overLimit("currency", "the operation has no limit in the currency of the transaction")
	}
	limit := all[at]
	most, times := limit.MaxAmount, limit.PerDay
	if reduced {
		if most = limit.MaxAmountUnverifiedSIM; most == "" {
			return RiskLimit{}, 0, simUnknown()
		}
		if limit.PerDayUnverifiedSIM > 0 {
			times = min(times, limit.PerDayUnverifiedSIM)
		}
	}
	return limit, times, compare(m.Amount, most)
}

// compare refuses an amount over most. It is exact: money is never a binary
// fraction (PXL-005).
func compare(amount, most string) error {
	value, err := decimal.Parse(amount)
	if err != nil || value.Sign() < 0 {
		return overLimit("amount", "the amount of the transaction is not a positive number")
	}
	bound, err := decimal.Parse(most)
	if err != nil {
		return errors.New("session: the app's risk limit is not a number")
	}
	if value.Cmp(bound) > 0 {
		return overLimit("amount", "the amount is over the app's limit for this channel")
	}
	return nil
}

// confirm opens the challenge, has the PIN checked with the summary, and records
// the approval.
func (i *Identity) confirm(ctx context.Context, a Action, t textrt.Transaction, secret string, used []Exception) (textrt.Approval, error) {
	challenge, err := i.deps.Challenges.Challenge(ctx, t)
	if err != nil {
		return textrt.Approval{}, fmt.Errorf("session: open the challenge: %w", err)
	}
	if challenge == "" {
		return textrt.Approval{}, plxerr.New(plxerr.USSDApprovalInvalid, "the gateway opened no challenge")
	}
	transaction := &delegate.Transaction{ChallengeID: challenge, Summary: t.Summary}
	how, err := i.pin(ctx, secret, transaction)
	if err != nil {
		return textrt.Approval{}, err
	}
	return i.confirmed(ctx, a, challenge, how, used)
}

// reservation is the day's counter an action was counted in. It keeps the day, so
// that an action given back after midnight does not free one of the new day.
type reservation struct{ key, name string }

const dayFormat = "2006-01-02"

// reserve counts the action before it runs, so that sessions in parallel cannot
// pass the limit together.
func (i *Identity) reserve(ctx context.Context, a Action, perDay int64) (reservation, error) {
	now := i.deps.Now().UTC()
	r := reservation{name: a.name(), key: "ussd-day:" + i.scope.App + ":" + i.scope.Environment + ":" + i.scope.NumberHash + ":" + a.name() + ":" + now.Format(dayFormat)}
	err := i.days.update(ctx, r.key, func(t *tally) (time.Duration, error) {
		if t.N >= perDay {
			return 0, overLimit("day", "the person has done this as often as the app allows in a day")
		}
		t.N++
		return untilTomorrow(now), nil
	})
	return r, err
}

func untilTomorrow(now time.Time) time.Duration {
	y, m, d := now.Date()
	return time.Date(y, m, d+1, 0, 0, 0, 0, time.UTC).Sub(now) + clockMargin
}

// giveBack takes an action out of its day again.
func (i *Identity) giveBack(ctx context.Context, r reservation) error {
	ctx, cancel := detached(ctx)
	defer cancel()
	err := i.days.update(ctx, r.key, func(t *tally) (time.Duration, error) {
		if t.N <= 0 {
			return 0, errKeep
		}
		t.N--
		return untilTomorrow(i.deps.Now().UTC()), nil
	})
	if errors.Is(err, errKeep) {
		return nil
	}
	return err
}

// giveBackQuietly is for an action that already has its error. What cannot be given
// back stays counted, which only makes the day's limit tighter.
func (i *Identity) giveBackQuietly(ctx context.Context, r reservation) {
	if err := i.giveBack(ctx, r); err != nil {
		i.warn(ctx, "an action that did not happen stays counted for the day", err)
	}
}

// Withdraw says that an approved action did not happen, for instance because the
// gateway refused the call, and gives its place in the day back. An action whose end
// is not known, such as one that timed out, stays counted. It has an effect once,
// in the step that approved the action.
func (i *Identity) Withdraw(ctx context.Context, challenge string) error {
	i.mu.Lock()
	r, ok := i.reserved[challenge]
	delete(i.reserved, challenge)
	i.mu.Unlock()
	if !ok {
		return nil
	}
	return errors.Join(i.giveBack(ctx, r), i.record(ctx, EventActionWithdrawn, r.name+": challenge "+challenge))
}
