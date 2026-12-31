// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// A session that came through the institution's own gateway brings its secret
// sealed (USSD-021, ADR-0146). Attempts, limits and the audit log are those of a
// PIN; only what is sent to the institution differs.

// nonceSize is the length of a nonce the role makes itself.
const nonceSize = 16

// NextSecret returns the one-time values of the next page of a secret, once:
// those the application gave, or a random nonce where it gives none.
func (i *Identity) NextSecret() (delegate.Sealing, error) {
	i.mu.Lock()
	defer i.mu.Unlock()
	if next := i.state.Sealing; next != nil {
		i.state.Sealing = nil
		return *next, nil
	}
	var nonce [nonceSize]byte
	if _, err := rand.Read(nonce[:]); err != nil {
		return delegate.Sealing{}, fmt.Errorf("session: nonce: %w", err)
	}
	// A name begins with a letter or a digit.
	return delegate.Sealing{Nonce: "n" + base64.RawURLEncoding.EncodeToString(nonce[:])}, nil
}

// remember keeps the values for the next page.
func (i *Identity) remember(next *delegate.Sealing) {
	if next == nil {
		return
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.Sealing = next
}

func sealedForm(s textrt.SealedSecret, approve bool) delegate.Verification {
	return delegate.Verification{Sealed: &delegate.Sealed{
		Envelope: s.Envelope, Statement: s.Statement, Content: string(s.Content), Shown: string(s.Shown),
		Challenge: s.Ticket.Challenge, ChallengeID: s.Ticket.ChallengeID, Approve: approve,
	}}
}

// VerifySealed has the institution check a sealed secret and keeps the token it
// gives for the session.
func (i *Identity) VerifySealed(ctx context.Context, s textrt.SealedSecret) (textrt.Identity, error) {
	v, err := i.check(ctx, "sign-in", sealedForm(s, false))
	if err != nil {
		return textrt.Identity{}, err
	}
	return textrt.Identity{Authenticated: true, User: v.User}, nil
}

// ApproveSealed has the institution check a sealed secret together with the
// content it confirms, after everything that could refuse the action.
func (i *Identity) ApproveSealed(ctx context.Context, t textrt.Transaction, s textrt.SealedSecret) (textrt.Approval, error) {
	a := Action{
		Subject:     Subject{DataSource: t.DataSource, Operation: t.Operation},
		SummaryHash: delegate.SummaryHash(t.Summary), Summary: t.Summary, asked: &inAppAnswer{},
	}
	amounts, err := contentAmounts(t.Summary)
	if err != nil {
		return textrt.Approval{}, err
	}
	return i.audited(ctx, a, amounts, func(ctx context.Context, used []Exception) (textrt.Approval, error) {
		out, err := i.confirmed(ctx, a, s.Ticket.ChallengeID, sealedForm(s, true), used)
		out.Shown = s.Shown
		return out, err
	})
}

// contentAmounts are the amounts of a content, which the app's limits bound. Its
// form was checked when the page was written.
func contentAmounts(content []byte) ([]money, error) {
	var c struct {
		Rows []confirm.Row `json:"rows"`
	}
	if json.Unmarshal(content, &c) != nil {
		return nil, plxerr.New(plxerr.USSDApprovalInvalid, "the content cannot be read")
	}
	out := []money{}
	for _, r := range c.Rows {
		if r.Type != confirm.TypeAmount {
			continue
		}
		amount, currency, ok := strings.Cut(r.Value, " ")
		if !ok {
			return nil, overLimit("amount", "the content does not say its amount")
		}
		out = append(out, money{Amount: amount, Currency: currency})
	}
	return out, nil
}

// confirmed has a secret checked together with what it confirms, and records the
// approval.
func (i *Identity) confirmed(ctx context.Context, a Action, challenge string, how delegate.Verification, used []Exception) (textrt.Approval, error) {
	v, err := i.check(ctx, a.name(), how)
	if err != nil {
		return textrt.Approval{}, err
	}
	if v.Approval == nil {
		return textrt.Approval{}, plxerr.New(plxerr.USSDApprovalInvalid, "the institution accepted the secret and approved nothing")
	}
	signature, err := json.Marshal(v.Approval)
	if err != nil {
		return textrt.Approval{}, errors.New("session: the approval has no JSON form")
	}
	for _, e := range used {
		if err := i.use(ctx, e, a.Subject); err != nil {
			return textrt.Approval{}, err
		}
	}
	if err := i.record(ctx, EventActionApproved, a.name()+": challenge "+challenge); err != nil {
		return textrt.Approval{}, err
	}
	return textrt.Approval{ChallengeID: challenge, Signature: signature}, nil
}
