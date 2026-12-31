// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// releaseChannel is the release channel the short codes serve: the one every
// environment has.
const releaseChannel = "production"

// noted gives the releases of an app and tells the caller of the step which
// one it got: the rules for the person are those of that release.
type noted struct{ textrun.Releases }

// For returns the release that serves a caller now.
func (n noted) For(ctx context.Context, ref release.Ref, who release.Caller) (*release.Serving, error) {
	out, err := n.Releases.For(ctx, ref, who)
	return out, note(ctx, out, err)
}

// Pinned returns the release a session began with.
func (n noted) Pinned(ctx context.Context, ref release.Ref, sequence int64) (*release.Serving, error) {
	out, err := n.Releases.Pinned(ctx, ref, sequence)
	return out, note(ctx, out, err)
}

func note(ctx context.Context, s *release.Serving, err error) error {
	if c, ok := callerOf(ctx); ok && err == nil {
		c.mu.Lock()
		defer c.mu.Unlock()
		c.step.Serving = s
	}
	return err
}

// opening is the executor that finds out who calls before a session starts
// (USSD-020).
type opening struct {
	textchan.Executor

	releases noted
}

// newOpening returns the executor of the sessions with the releases of the
// deployment.
func newOpening(o Options) (opening, error) {
	releases := noted{o.Releases}
	x, err := textrun.New(textrun.Options{Releases: releases, Service: service, Log: o.Log})
	if err != nil {
		return opening{}, fmt.Errorf("sessions: %w", err)
	}
	return opening{Executor: x, releases: releases}, nil
}

// service says how the app of the event that is being answered is served.
func service(ctx context.Context, app, environment string) (textrun.Service, error) {
	c, ok := callerOf(ctx)
	if !ok {
		return textrun.Service{}, errors.New("sessions: a step without its caller")
	}
	s := c.at()
	return textrun.Service{
		Ref:    release.Ref{Organization: s.Organization, App: app, Environment: environment, Channel: releaseChannel},
		Region: s.Region,
	}, nil
}

// Start opens a session for the person the institution names.
func (x opening) Start(ctx context.Context, app, environment string, o textchan.StartOptions, h textrt.Host) (textchan.Run, error) {
	if own, ok := h.(*host); ok && own.parts.People != nil {
		if err := x.arrive(ctx, own, &o); err != nil {
			return nil, err
		}
	}
	run, err := x.Executor.Start(ctx, app, environment, o, h)
	return observe(ctx, run, err)
}

// arrive asks who calls. The rules for that are those of the release the
// number gets; the person the institution names may then get another one
// (CHN-023), whose rules count from there on.
func (x opening) arrive(ctx context.Context, h *host, o *textchan.StartOptions) error {
	s := h.caller.at()
	at, err := service(ctx, s.App, s.Environment)
	if err != nil {
		return err
	}
	who := release.Caller{UserHash: release.UserHash(o.Subject), Locale: o.Locale, Region: at.Region}
	if _, err := x.releases.For(ctx, at.Ref, who); err != nil {
		return fmt.Errorf("sessions: find the rules of the app: %w", err)
	}
	i, err := h.identity(ctx)
	if err != nil {
		return err
	}
	if err := i.Admit(ctx); err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	person := i.Identify(ctx)
	if person.UserID != "" {
		o.Subject = person.UserID
	}
	if o.Locale == "" {
		o.Locale = person.Locale
	}
	o.Identity = i.Identified()
	h.caller.profile.told(person.Consent)
	if chosen, err := h.caller.profile.load(ctx); err == nil {
		h.caller.chose(chosen)
	}
	return h.keep(ctx, i)
}

// identity returns the person of the step. What earlier steps found out is in
// the entry of the session, sealed by the identity itself (CHN-012).
func (h *host) identity(ctx context.Context) (*session.Identity, error) {
	if h.parts.People == nil {
		return nil, notAvailable("sign-in")
	}
	c := h.caller
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.identity != nil && c.rules == c.step.Serving {
		return c.identity, nil
	}
	i, err := h.parts.People.Open(ctx, c.step, h)
	if err != nil {
		return nil, err //nolint:wrapcheck // the part names itself
	}
	kept := c.entry.Person
	if c.identity != nil {
		if kept, err = c.identity.State(); err != nil {
			return nil, err //nolint:wrapcheck // the identity names itself
		}
	}
	if kept != nil {
		if err := i.Restore(kept); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
	}
	c.identity, c.rules = i, c.step.Serving
	return i, nil
}

// keep stores what was found out about the person for the next step.
func (h *host) keep(ctx context.Context, i *session.Identity) error {
	state, err := i.State()
	if err != nil {
		return err //nolint:wrapcheck // the identity names itself
	}
	h.caller.mu.Lock()
	h.caller.entry.Person = state
	h.caller.mu.Unlock()
	return h.caller.save(ctx, h.index)
}

// VerifyPIN has the institution check a PIN (USSD-020, USSD-021).
func (h *host) VerifyPIN(ctx context.Context, secret string) (textrt.Identity, error) {
	if err := h.caller.mayTakePIN(); err != nil {
		return textrt.Identity{}, err
	}
	i, err := h.identity(ctx)
	if err != nil {
		return textrt.Identity{}, err
	}
	out, err := i.VerifyPIN(ctx, secret)
	if err != nil {
		return textrt.Identity{}, err //nolint:wrapcheck // a domain error
	}
	return out, h.keep(ctx, i)
}

// Approve has the institution check a PIN with the summary of a transaction
// (USSD-027).
func (h *host) Approve(ctx context.Context, t textrt.Transaction, secret string) (textrt.Approval, error) {
	if err := h.caller.mayTakePIN(); err != nil {
		return textrt.Approval{}, err
	}
	i, err := h.identity(ctx)
	if err != nil {
		return textrt.Approval{}, err
	}
	out, err := i.Approve(ctx, t, secret)
	if err != nil {
		return textrt.Approval{}, err //nolint:wrapcheck // a domain error
	}
	return out, h.keep(ctx, i)
}

// Seals says whether the institution's own gateway takes the secrets of the
// session.
func (h *host) Seals() bool { return h.caller.at().Own.Secrets }

// OpenSecret gives the one-time values of the page of a content (USSD-021).
func (h *host) OpenSecret(ctx context.Context, r textrt.SecretRequest) (textrt.SecretTicket, error) {
	i, err := h.sealed(ctx)
	if err != nil {
		return textrt.SecretTicket{}, err
	}
	next, err := i.NextSecret()
	if err != nil {
		return textrt.SecretTicket{}, err //nolint:wrapcheck // the identity names itself
	}
	out := textrt.SecretTicket{Nonce: next.Nonce, ID: next.ID}
	own := h.caller.at().Own
	switch {
	case r.DataSource == "":
		if _, err := rand.Read(out.Challenge[:]); err != nil {
			return textrt.SecretTicket{}, fmt.Errorf("sessions: challenge: %w", err)
		}
	case r.OwnChallenge && (own.Purpose == "" || own.Application == ""):
		return textrt.SecretTicket{}, plxerr.New(plxerr.PreconditionFailed, "the connection does not name the purpose and the application of a confirmation")
	case r.OwnChallenge:
		out.Challenge = confirm.Challenge(own.Purpose, own.Application, r.Content)
	default:
		calls, err := h.calls()
		if err != nil {
			return textrt.SecretTicket{}, err
		}
		id, challenge, err := calls.ContentChallenge(ctx, textrt.Transaction{DataSource: r.DataSource, Operation: r.Operation, Summary: r.Content})
		if err != nil {
			return textrt.SecretTicket{}, err //nolint:wrapcheck // a domain error
		}
		if id == "" || len(challenge) != confirm.ChallengeSize {
			return textrt.SecretTicket{}, plxerr.New(plxerr.USSDApprovalInvalid, "the gateway opened no challenge")
		}
		out.ChallengeID, out.Challenge = id, [confirm.ChallengeSize]byte(challenge)
	}
	return out, h.keep(ctx, i)
}

// sealed returns the person of a session that takes sealed secrets.
func (h *host) sealed(ctx context.Context) (*session.Identity, error) {
	if !h.Seals() {
		return nil, plxerr.New(plxerr.PreconditionFailed, "the session did not come through a gateway that seals")
	}
	if err := h.caller.mayTakePIN(); err != nil {
		return nil, err
	}
	return h.identity(ctx)
}

// VerifySealed has the institution check a sealed secret.
func (h *host) VerifySealed(ctx context.Context, s textrt.SealedSecret) (textrt.Identity, error) {
	i, err := h.sealed(ctx)
	if err != nil {
		return textrt.Identity{}, err
	}
	out, err := i.VerifySealed(ctx, s)
	// The institution's values for the next secret are kept also after a wrong
	// one.
	return out, errors.Join(err, h.keep(ctx, i))
}

// ApproveSealed has the institution check a sealed secret with the content it
// confirms.
func (h *host) ApproveSealed(ctx context.Context, t textrt.Transaction, s textrt.SealedSecret) (textrt.Approval, error) {
	i, err := h.sealed(ctx)
	if err != nil {
		return textrt.Approval{}, err
	}
	out, err := i.ApproveSealed(ctx, t, s)
	return out, errors.Join(err, h.keep(ctx, i))
}

// withdraw takes a transaction that did not happen out of the day's count.
func (h *host) withdraw(ctx context.Context, challenge string) {
	i, err := h.identity(ctx)
	if err == nil {
		err = i.Withdraw(ctx, challenge)
	}
	if err != nil {
		h.log.WarnContext(ctx, "a refused transaction stays counted", "code", describe(err))
	}
}

// refusal says whether the gateway answers with a code before it forwards a
// call. Of every other failure it is not known whether the institution got
// the transaction.
func refusal(code plxerr.Code) bool {
	switch code {
	case plxerr.USSDApprovalInvalid, plxerr.ChannelNotAllowed, plxerr.ExceptionFactorsMissing, plxerr.SessionTokenInvalid,
		plxerr.ServerRuntimeRefused, plxerr.GatewayUpstreamUnknown, plxerr.GatewayDestinationRefused, plxerr.GatewayRateLimited:
		return true
	default:
		return false
	}
}

// evidence is what the gateway is told of the person with a call. It checks
// all of it again.
func (h *host) evidence(ctx context.Context) (upstream.Evidence, error) {
	i, err := h.identity(ctx)
	if err != nil {
		return upstream.Evidence{}, err
	}
	token, err := i.Token()
	if err != nil {
		return upstream.Evidence{}, err //nolint:wrapcheck // a domain error
	}
	exception, err := i.Reliance(ctx)
	if err != nil {
		return upstream.Evidence{}, err //nolint:wrapcheck // a domain error
	}
	out := upstream.Evidence{Token: token, SIMUnknown: i.SIMUnknown(), ExceptionID: exception}
	for _, f := range i.Factors() {
		out.Factors = append(out.Factors, string(f))
	}
	return out, nil
}

// owner returns the step with the person the institution named, whose user
// data follows them across channels (CHN-018).
func (h *host) owner(ctx context.Context) (Step, error) {
	s := h.caller.at()
	if h.parts.People == nil {
		return s, nil
	}
	i, err := h.identity(ctx)
	if err != nil {
		return Step{}, err
	}
	s.User = i.UserID()
	return s, nil
}

// Load returns what the person chose before.
func (h *host) Load(ctx context.Context) (textrt.Profile, error) { return h.caller.profile.load(ctx) }

// Save keeps what the person has chosen now. An institution that knows them
// is told what they said about their data (CHN-021); when it cannot be
// reached the answer still counts here.
func (h *host) Save(ctx context.Context, next textrt.Profile) error {
	before, _ := h.caller.profile.load(ctx)
	user := ""
	if h.parts.People != nil {
		i, err := h.identity(ctx)
		if err == nil {
			user = i.UserID()
			if user != "" && next.Consent != before.Consent && next.Consent != textrt.ConsentUnknown {
				err = h.tell(ctx, i, next.Consent == textrt.ConsentGranted)
			}
		}
		if err != nil {
			h.log.WarnContext(ctx, "the institution was not told about a consent", "code", describe(err))
		}
	}
	if err := h.caller.profile.save(ctx, next, user); err != nil {
		return err
	}
	h.caller.chose(next)
	return h.caller.save(ctx, h.index)
}

// tell gives the person's answer to the institution.
func (h *host) tell(ctx context.Context, i *session.Identity, granted bool) error {
	if err := i.SetConsent(ctx, granted); err != nil {
		return err //nolint:wrapcheck // the identity names itself
	}
	return h.keep(ctx, i)
}

// consentOf is an answer the institution has, as the runtime names it.
func consentOf(c delegate.Consent) textrt.Consent {
	switch c {
	case delegate.ConsentGranted:
		return textrt.ConsentGranted
	case delegate.ConsentRefused:
		return textrt.ConsentRefused
	default:
		return textrt.ConsentUnknown
	}
}
