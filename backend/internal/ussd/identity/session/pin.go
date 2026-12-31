// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"strconv"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

// The details of the errors a caller may show.
const (
	// DetailAttempts of PLX-6300 is how many attempts are left.
	DetailAttempts = "attemptsLeft"
	// DetailOutcome of PLX-6300 is the institution's outcome when it is not simply
	// a wrong PIN, such as "expired".
	DetailOutcome = "outcome"
	// DetailMinutes of PLX-6301 is how many minutes the lock still lasts.
	DetailMinutes = "minutes"
)

// The shortest and longest PIN of ISO 9564-1.
const minPIN, maxPIN = 4, 12

// wellFormed says whether secret can be a PIN. What cannot is not worth an attempt.
func wellFormed(secret string) bool {
	if len(secret) < minPIN || len(secret) > maxPIN {
		return false
	}
	for i := range len(secret) {
		if secret[i] < '0' || secret[i] > '9' {
			return false
		}
	}
	return true
}

// VerifyPIN has the institution check a PIN and keeps the token it gives for the
// session (USSD-020 to USSD-023).
func (i *Identity) VerifyPIN(ctx context.Context, secret string) (textrt.Identity, error) {
	how, err := i.pin(ctx, secret, nil)
	if err != nil {
		return textrt.Identity{}, err
	}
	v, err := i.check(ctx, "sign-in", how)
	if err != nil {
		return textrt.Identity{}, err
	}
	return textrt.Identity{Authenticated: true, User: v.User}, nil
}

// pin seals a PIN for the institution.
func (i *Identity) pin(ctx context.Context, secret string, t *delegate.Transaction) (delegate.Verification, error) {
	if !wellFormed(secret) {
		return delegate.Verification{}, plxerr.New(plxerr.PINRejected, "a PIN has %d to %d digits", minPIN, maxPIN)
	}
	envelope, err := i.seal(ctx, secret, t)
	if err != nil {
		return delegate.Verification{}, err
	}
	return delegate.Verification{PIN: envelope, Transaction: t}, nil
}

// check counts a sealed secret, has it checked and acts on the outcome. what
// names the occasion in the audit log.
//
// The attempt is counted before the institution is asked, so that sessions in
// parallel cannot share one, and it stays counted when no usable answer comes: an
// institution that fails only on wrong PINs would otherwise allow any number of
// them.
func (i *Identity) check(ctx context.Context, what string, how delegate.Verification) (delegate.Verified, error) {
	how.ProofKey = i.deps.ProofKey
	left, err := i.countAttempt(ctx)
	if err != nil {
		return delegate.Verified{}, err
	}
	v, err := i.deps.Delegate.Verify(ctx, i.caller(), how)
	if err != nil {
		return delegate.Verified{}, i.failed(ctx, what, "no answer", left, unanswered(err))
	}
	i.remember(v.Sealing)
	switch v.Outcome {
	case delegate.OK:
		return v, i.accepted(ctx, what, v)
	case delegate.Expired:
		// The PIN is right, so nobody is guessing.
		i.clearAttempts(ctx)
		return delegate.Verified{}, i.failed(ctx, what, string(v.Outcome), i.rules.attempts, rejected(v.Outcome, nil))
	case delegate.Locked:
		return delegate.Verified{}, i.lockedThere(ctx, what, v.UnlockAt)
	case delegate.Wrong:
		// The person is told the smaller of the two counts, the institution's and
		// Plux's, because either of them locks.
		shown := left
		if v.AttemptsLeft != nil {
			shown = min(left, int64(*v.AttemptsLeft))
		}
		return delegate.Verified{}, i.failed(ctx, what, string(v.Outcome), left, rejected("", &shown))
	case delegate.Refused, delegate.Unregistered:
		return delegate.Verified{}, i.failed(ctx, what, string(v.Outcome), left, rejected(v.Outcome, nil))
	}
	return delegate.Verified{}, i.failed(ctx, what, "no answer", left, unanswered(errors.New("the outcome is not known")))
}

// seal closes the PIN to the institution's current key. The PIN is overwritten as
// far as Go allows: the string it came in belongs to the caller and cannot be.
func (i *Identity) seal(ctx context.Context, secret string, t *delegate.Transaction) (pinenv.Envelope, error) {
	key, err := i.deps.Registry.SealingKey(ctx, i.scope.app())
	if err != nil {
		return pinenv.Envelope{}, fmt.Errorf("session: read the institution's key: %w", err)
	}
	if key.Key == nil {
		return pinenv.Envelope{}, plxerr.New(plxerr.AuthDelegateFailed, "the app has no key of the institution to seal a PIN to")
	}
	binding := pinenv.Binding{App: i.scope.App, Environment: i.scope.EnvironmentKey, Session: i.scope.Session}
	if _, err := rand.Read(binding.Nonce[:]); err != nil {
		return pinenv.Envelope{}, fmt.Errorf("session: nonce: %w", err)
	}
	if t != nil {
		binding.SummaryHash = delegate.SummaryHash(t.Summary)
	}
	plain := []byte(secret)
	defer clear(plain)
	envelope, err := pinenv.Seal(plain, key.Key, key.ID, binding, nil)
	if err != nil {
		return pinenv.Envelope{}, fmt.Errorf("session: seal the PIN: %w", err)
	}
	return envelope, nil
}

// clockMargin is how much longer than needed a counter is kept, so that a cache
// whose clock runs ahead does not end a lock early.
const clockMargin = time.Minute

func (i *Identity) attemptsKey() string {
	return "ussd-pin:" + i.scope.App + ":" + i.scope.NumberHash
}

// countAttempt takes one of the attempts and returns how many are left after it.
// The last one starts the lock, which a right PIN ends again.
func (i *Identity) countAttempt(ctx context.Context) (int64, error) {
	var left int64
	var locked error
	err := i.pins.update(ctx, i.attemptsKey(), func(t *tally) (time.Duration, error) {
		now := i.deps.Now()
		if t.Until > now.UnixMilli() {
			return 0, t.lockedOut(now)
		}
		if t.Until != 0 {
			*t = tally{}
		}
		locked = nil
		until := now.Add(i.rules.lockout).UnixMilli()
		if t.N >= i.rules.attempts {
			// The setting became tighter since the last attempt.
			t.Until = until
			locked = t.lockedOut(now)
			return i.rules.lockout + clockMargin, nil
		}
		t.N++
		if left = i.rules.attempts - t.N; left == 0 {
			t.Until = until
		}
		return i.rules.lockout + clockMargin, nil
	})
	if err == nil {
		err = locked
	}
	return left, err
}

// clearAttempts forgets the attempts after a right PIN. A failure does not undo the
// PIN: the attempts then count on, which is the safe side.
func (i *Identity) clearAttempts(ctx context.Context) {
	ctx, cancel := detached(ctx)
	defer cancel()
	if err := i.pins.clear(ctx, i.attemptsKey()); err != nil {
		i.warn(ctx, "the attempts could not be cleared", err)
	}
}

// accepted takes the token of a right PIN, if it is good for this session.
func (i *Identity) accepted(ctx context.Context, what string, v delegate.Verified) error {
	i.clearAttempts(ctx)
	until, err := i.bind(v)
	if err != nil {
		return i.failed(ctx, what, "token refused", i.rules.attempts, err)
	}
	if err := i.record(ctx, EventPINVerified, what); err != nil {
		return err
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.Known, i.state.UserID = true, v.UserID
	i.state.Token, i.state.TokenUntil = v.Token.Reveal(), until
	i.user.values = v.User
	return nil
}

// failed records that a PIN did not let the person in and returns the error they
// get. When that was the last attempt Plux gives, countAttempt has already set the
// lock, and a wrong PIN is answered with it.
func (i *Identity) failed(ctx context.Context, what, reason string, left int64, err error) error {
	if e := i.record(ctx, EventPINFailed, what+": "+reason); e != nil {
		return e
	}
	if left > 0 {
		return err
	}
	now := i.deps.Now()
	lock := tally{Until: now.Add(i.rules.lockout).UnixMilli()}
	if e := i.record(ctx, EventPINLocked, what); e != nil {
		return e
	}
	if code, _ := plxerr.CodeOf(err); code == plxerr.PINRejected {
		return lock.lockedOut(now)
	}
	return err
}

// lockedThere respects a lock of the institution. Plux asks again at the latest
// when its own lock would end, because the institution may lift its lock early.
func (i *Identity) lockedThere(ctx context.Context, what string, unlockAt time.Time) error {
	ctx, cancel := detached(ctx)
	defer cancel()
	var locked error
	err := i.pins.update(ctx, i.attemptsKey(), func(t *tally) (time.Duration, error) {
		now := i.deps.Now()
		until := now.Add(i.rules.lockout)
		t.Unlock = 0
		if unlockAt.After(now) {
			t.Unlock = unlockAt.UnixMilli()
			if unlockAt.Before(until) {
				until = unlockAt
			}
		}
		t.Until = max(t.Until, until.UnixMilli())
		locked = t.lockedOut(now)
		return i.rules.lockout + clockMargin, nil
	})
	if err != nil {
		return err
	}
	for _, e := range []struct {
		event  Event
		detail string
	}{{EventPINFailed, what + ": locked"}, {EventPINLocked, what + ": by the institution"}} {
		if err := i.record(ctx, e.event, e.detail); err != nil {
			return err
		}
	}
	return locked
}

// lockedOut is the error of a lock with the time that is left, in full minutes.
func (t tally) lockedOut(now time.Time) error {
	left := time.Duration(max(t.Until, t.Unlock)-now.UnixMilli()) * time.Millisecond
	minutes := strconv.FormatInt(max(1, int64((left+time.Minute-1)/time.Minute)), 10)
	return &plxerr.Error{
		Code: plxerr.PINLockedOut, Message: "too many wrong PINs; the lock ends in " + minutes + " minutes",
		Details: map[string]string{DetailMinutes: minutes},
	}
}

func rejected(outcome delegate.Outcome, left *int64) error {
	e := &plxerr.Error{Code: plxerr.PINRejected, Message: "the institution did not accept the PIN", Details: map[string]string{}}
	if outcome != "" {
		e.Details[DetailOutcome] = string(outcome)
	}
	if left != nil {
		e.Details[DetailAttempts] = strconv.FormatInt(*left, 10)
	}
	return e
}

// unanswered keeps the code of a delegate's failure.
func unanswered(err error) error {
	if _, ok := plxerr.CodeOf(err); ok {
		return fmt.Errorf("session: verify the PIN: %w", err)
	}
	return plxerr.Wrap(plxerr.AuthDelegateFailed, err, "the institution did not verify the PIN")
}
