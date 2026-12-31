// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Factor is something that was verified about the person (ADR-0127).
type Factor string

// The factors.
const (
	// FactorSIM is the operator's number with the SIM-swap rule satisfied.
	FactorSIM Factor = "sim"
	// FactorPIN is a PIN the institution verified in this session.
	FactorPIN Factor = "pin"
	// FactorInApp is an approval in the registered app at AL2.
	FactorInApp Factor = "inapp"
)

// Exception is an approved exception of the app for a channel (USSD-026).
type Exception struct {
	ID, Channel string
	// Guards are the guards it covers; empty covers the whole app.
	Guards []string
	// Factors are what has to be verified, all of them. An exception that names
	// none covers nothing.
	Factors []Factor
	// AcceptUnknownSIM says that the approver accepted an operator that gives no
	// SIM-swap answer.
	AcceptUnknownSIM bool
	ExpiresAt        time.Time
}

// Level is a level of assurance, AL0 to AL3 (SEC-007).
type Level uint8

// Subject is what is asked for: a guard, an operation, or with neither the app as
// a whole.
type Subject struct {
	Guard                 string
	DataSource, Operation string
}

// name is the subject in the audit log and in errors.
func (s Subject) name() string {
	switch {
	case s.Guard != "":
		return "guard " + s.Guard
	case s.DataSource != "" || s.Operation != "":
		return s.DataSource + "." + s.Operation
	}
	return "the app"
}

// Action is a sensitive operation the person confirms. It prints as nothing: the
// summary says what they pay, and to whom.
type Action struct {
	hidden

	Subject

	// SummaryHash is the SHA-256 of what the person was shown; empty for
	// something that is no transaction.
	SummaryHash []byte
	// Summary is the canonical JSON (RFC 8785) of it, and UserID the
	// institution's identifier of the person as far as the session knows it. An
	// approval in the registered app needs both (USSD-028).
	Summary []byte
	UserID  string

	// asked is the answer of the app for this one attempt: an approval is good
	// once, and an exception and a limit may both ask for it.
	asked *inAppAnswer
}

// inAppAnswer remembers what InApp said, and whether it could have the action wait
// for the person: it can for one it knows.
type inAppAnswer struct{ known, ok, waits bool }

// explain adds to the refusal of an action that it waits in the app.
func (a *inAppAnswer) explain(err error) error {
	var missing *plxerr.Error
	if !a.waits || !errors.As(err, &missing) || missing.Code != plxerr.ExceptionFactorsMissing {
		return err
	}
	return missing.WithDetail(DetailApproval, approvalInApp) //nolint:wrapcheck // the error of this package with one detail more
}

func (e Exception) covers(s Subject, channel string, now time.Time) bool {
	if e.Channel != channel || len(e.Factors) == 0 || !now.Before(e.ExpiresAt) {
		return false
	}
	return len(e.Guards) == 0 || (s.Guard != "" && slices.Contains(e.Guards, s.Guard))
}

// Admit says whether the app may open on the channel at all. Where the security
// configuration allows it only by exception, there has to be one for the whole app;
// its factors are asked for by what needs them, since nobody can enter a PIN before
// the app has opened.
func (i *Identity) Admit(ctx context.Context) error {
	if !i.rules.exceptionOnly {
		return nil
	}
	all, err := i.exceptions(ctx)
	if err != nil {
		return err
	}
	for _, e := range all {
		if e.covers(Subject{}, i.scope.Channel, i.deps.Now()) {
			return i.use(ctx, e, Subject{})
		}
	}
	return notCovered(Subject{})
}

// Require says whether a guard or an operation that needs a level of assurance may
// go on. A text session has AL0, so anything above needs an exception all of whose
// factors are satisfied now; under `exceptionOnly` everything does (ADR-0127).
func (i *Identity) Require(ctx context.Context, s Subject, need Level) error {
	if need == 0 && !i.rules.exceptionOnly {
		return nil
	}
	e, err := i.cover(ctx, demand{Action: Action{Subject: s}})
	if err != nil {
		return err
	}
	return i.use(ctx, e, s)
}

// demand is what an exception is looked for.
type demand struct {
	Action

	// pinFollows says that the action runs only after a PIN was verified for it.
	pinFollows bool
	// unknownSIM asks for an exception that accepts an unknown SIM-swap answer.
	unknownSIM bool
}

func (i *Identity) exceptions(ctx context.Context) ([]Exception, error) {
	all, err := i.deps.Registry.Exceptions(ctx, i.scope.app())
	if err != nil {
		return nil, fmt.Errorf("session: read the exceptions: %w", err)
	}
	return all, nil
}

// cover finds an exception for d whose factors are all satisfied.
func (i *Identity) cover(ctx context.Context, d demand) (Exception, error) {
	all, err := i.exceptions(ctx)
	if err != nil {
		return Exception{}, err
	}
	var missing []Factor
	for _, e := range all {
		if !e.covers(d.Subject, i.scope.Channel, i.deps.Now()) || (d.unknownSIM && !e.AcceptUnknownSIM) {
			continue
		}
		lacks, err := i.lacking(ctx, e, d)
		if err != nil {
			return Exception{}, err
		}
		if len(lacks) == 0 {
			return e, nil
		}
		if missing == nil {
			missing = lacks
		}
	}
	if missing == nil {
		return Exception{}, notCovered(d.Subject)
	}
	return Exception{}, factorsMissing(d.Subject, missing...)
}

// lacking returns the factors of e that are not satisfied now. A factor this
// version does not know never is.
func (i *Identity) lacking(ctx context.Context, e Exception, d demand) ([]Factor, error) {
	var out []Factor
	for _, f := range e.Factors {
		ok := false
		switch f {
		case FactorPIN:
			i.mu.Lock()
			ok = d.pinFollows || i.state.signedIn(i.deps.Now())
			i.mu.Unlock()
		case FactorSIM:
			ok = i.simSatisfies(ctx, e)
		case FactorInApp:
			var err error
			if ok, err = i.approvedInApp(ctx, d.Action); err != nil {
				return nil, err
			}
		}
		if !ok {
			out = append(out, f)
		}
	}
	return out, nil
}

func (i *Identity) approvedInApp(ctx context.Context, a Action) (bool, error) {
	if i.deps.InApp == nil {
		return false, nil
	}
	if a.asked != nil && a.asked.known {
		return a.asked.ok, nil
	}
	i.mu.Lock()
	a.UserID = i.state.UserID
	i.mu.Unlock()
	ok, err := i.deps.InApp.Approved(ctx, a)
	if err != nil {
		return false, fmt.Errorf("session: ask for the approval in the app: %w", err)
	}
	if a.asked != nil {
		*a.asked = inAppAnswer{known: true, ok: ok, waits: !ok && a.UserID != ""}
	}
	if ok {
		i.mu.Lock()
		defer i.mu.Unlock()
		i.inApp = true
	}
	return ok, nil
}

// Reliance returns the exception a call of this session can rely on at the
// gateway, which checks it again: one that covers the whole app, the first whose
// factors are verified, or else the first of all, so that the gateway can say what
// is missing. It is empty when there is none. An exception that asks for the SIM has
// the operator asked.
func (i *Identity) Reliance(ctx context.Context) (string, error) {
	all, err := i.exceptions(ctx)
	if err != nil {
		return "", err
	}
	first := ""
	for _, e := range all {
		if len(e.Guards) > 0 || !e.covers(Subject{}, i.scope.Channel, i.deps.Now()) {
			continue
		}
		lacks, err := i.lacking(ctx, e, demand{})
		if err != nil {
			return "", err
		}
		if len(lacks) == 0 {
			return e.ID, nil
		}
		if first == "" {
			first = e.ID
		}
	}
	return first, nil
}

// use audits the first use of an exception in the session. What cannot be recorded
// is not allowed.
func (i *Identity) use(ctx context.Context, e Exception, s Subject) error {
	i.mu.Lock()
	known := slices.Contains(i.state.Used, e.ID)
	i.mu.Unlock()
	if known {
		return nil
	}
	if err := i.record(ctx, EventExceptionUsed, e.ID+" for "+s.name()); err != nil {
		return err
	}
	i.mu.Lock()
	defer i.mu.Unlock()
	i.state.Used = append(i.state.Used, e.ID)
	return nil
}

// Factors returns what was verified about the person, for the gateway to state to
// the upstream. An unknown SIM-swap answer is not `sim`, whatever rule accepted it:
// the upstream is told what was verified, not what was let pass.
func (i *Identity) Factors() []Factor {
	i.mu.Lock()
	defer i.mu.Unlock()
	now := i.deps.Now()
	var out []Factor
	if i.state.SIM != nil && i.state.SIM.clean(now, i.rules.block) {
		out = append(out, FactorSIM)
	}
	if i.state.signedIn(now) {
		out = append(out, FactorPIN)
	}
	if i.inApp {
		out = append(out, FactorInApp)
	}
	return out
}

func notCovered(s Subject) error {
	return plxerr.New(plxerr.ChannelNotAllowed, "%s is not available on this channel without an approved exception", s.name())
}

// DetailApproval of PLX-6305 is "app" when the action waits for the person in the
// registered app, so that they can be told to approve it there and dial again
// (USSD-028).
const (
	DetailApproval = "approval"
	approvalInApp  = "app"
)

// DetailMissing of PLX-6305 names the factors that are missing.
const DetailMissing = "missing"

func factorsMissing(s Subject, missing ...Factor) error {
	names := make([]string, len(missing))
	for n, f := range missing {
		names[n] = string(f)
	}
	return &plxerr.Error{
		Code: plxerr.ExceptionFactorsMissing, Message: s.name() + " needs factors the session has not verified",
		Details: map[string]string{DetailMissing: strings.Join(names, " ")},
	}
}
