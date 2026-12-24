// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"context"
	"crypto/ecdsa"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Exception lets the sessions of a text channel into what their assurance
// would refuse (USSD-026, ADR-0127).
type Exception struct {
	ID, AppID, EnvironmentID, Channel string
	// Guards are the guards it is limited to; empty is the whole app. Only an
	// exception for the whole app covers a call of the gateway: which guard
	// led to a call only the runtime could say.
	Guards []string
	// Factors are what the session must have verified, all of them.
	Factors []string
	// AcceptUnknownSIM says that the approver accepted an operator that gives
	// no SIM-swap answer: FactorSIM is then not asked of a session whose
	// runtime says that the answer is unknown.
	AcceptUnknownSIM bool
	// Active is false for one that is not approved or was revoked.
	Active    bool
	ExpiresAt time.Time
}

// Exceptions reads the exceptions of an environment.
type Exceptions interface {
	Exceptions(ctx context.Context, organizationID, appID, environmentID string) ([]Exception, error)
}

// ApprovalKey is a public key an institution signs the approval of a
// transaction with (USSD-027).
type ApprovalKey struct {
	ID     string
	Public *ecdsa.PublicKey
}

// ApprovalKeys reads the keys of an environment's institution that are valid
// now. There may be two while a key is replaced, and none.
type ApprovalKeys interface {
	ApprovalKeys(ctx context.Context, organizationID, appID, environmentID string) ([]ApprovalKey, error)
}

// TextPolicy is what the security configuration of an environment says about
// a text channel.
type TextPolicy struct {
	// ExceptionOnly refuses the channel to an app without an exception.
	ExceptionOnly bool
	// TokenLifetime is the longest lifetime of a person's token.
	TokenLifetime time.Duration
}

// TextAccess is what the gateway needs to serve text channels.
type TextAccess struct {
	Exceptions Exceptions
	// Policy returns the policy of a channel in an environment.
	Policy func(ctx context.Context, appID, environmentID, channel string) (TextPolicy, error)
	// Users verifies the institution's tokens as it verifies the tokens hosts
	// exchange: with the provider the environment has registered.
	Users *Exchanger
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

func (t *TextAccess) check() error {
	if t != nil && (t.Exceptions == nil || t.Policy == nil || t.Users == nil) {
		return errors.New("gateway: text channels need exceptions, a policy and the verification of users")
	}
	return nil
}

func (t *TextAccess) now() time.Time {
	if t.Now != nil {
		return t.Now()
	}
	return time.Now()
}

// grant is what let a caller past the assurance check: nothing, for one whose
// level is enough, or an exception whose factors remain to be checked.
type grant struct {
	policy    TextPolicy
	exception *Exception
}

// admit requires an assurance level of a caller (SEC-007). A text session has
// the lowest one, and gets past a higher demand, or past a policy that shuts
// the channel, only with an exception that the gateway finds itself. The
// factors of the exception are checked by satisfied, once it is known who the
// person is.
func (g *Gateway) admit(ctx context.Context, c Caller, need string) (grant, error) {
	enough := need == "" || AssuranceRank(need) <= 0 || AssuranceRank(c.id.Assurance) >= AssuranceRank(need)
	if c.text == nil {
		if !enough {
			return grant{}, plxerr.New(plxerr.AssuranceInsufficient, "this call needs assurance level %s", need)
		}
		return grant{}, nil
	}
	if g.o.Text == nil {
		return grant{}, plxerr.New(plxerr.ChannelNotAllowed, "this server serves no text channels")
	}
	policy, err := g.o.Text.Policy(ctx, c.id.AppID, c.id.EnvironmentID, c.text.Channel)
	if err != nil {
		return grant{}, err
	}
	if enough && !policy.ExceptionOnly {
		return grant{policy: policy}, nil
	}
	e, err := g.o.Text.exception(ctx, c)
	if err != nil {
		return grant{}, err
	}
	return grant{policy: policy, exception: &e}, nil
}

// exception finds the exception a session relies on. Why it does not help is
// not told apart: the runtime named something that covers nothing.
func (t *TextAccess) exception(ctx context.Context, c Caller) (Exception, error) {
	refused := plxerr.New(plxerr.ChannelNotAllowed, "the call needs an approved exception for the channel %s", c.text.Channel)
	if c.text.ExceptionID == "" {
		return Exception{}, refused
	}
	all, err := t.Exceptions.Exceptions(ctx, c.id.OrganizationID, c.id.AppID, c.id.EnvironmentID)
	if err != nil {
		return Exception{}, fmt.Errorf("gateway: read the exceptions: %w", err)
	}
	i := slices.IndexFunc(all, func(e Exception) bool { return e.ID == c.text.ExceptionID })
	if i < 0 {
		return Exception{}, refused
	}
	e := all[i]
	// The reader answers for one environment; it is checked again here, so
	// that a mistake there cannot lend one app the exception of another.
	if e.AppID != c.id.AppID || e.EnvironmentID != c.id.EnvironmentID || e.Channel != c.text.Channel ||
		!e.Active || !t.now().Before(e.ExpiresAt) || len(e.Guards) > 0 || len(e.Factors) == 0 {
		return Exception{}, refused
	}
	return e, nil
}

// satisfied requires every factor the exception names. A SIM that may have been
// swapped is no reason to pass: only an answer the runtime says is unknown is
// what the approver accepted.
func (a grant) satisfied(c Caller, factors []string) error {
	if a.exception == nil {
		return nil
	}
	for _, f := range a.exception.Factors {
		if f == FactorSIM && a.exception.AcceptUnknownSIM && c.text != nil && c.text.SIMUnknown {
			continue
		}
		if !slices.Contains(factors, f) {
			return plxerr.New(plxerr.ExceptionFactorsMissing, "the session has not verified the factor %s", f)
		}
	}
	return nil
}

// identify verifies the token of the person a call is made for: the Plux user
// token of a device, bound to it and to the audience, or the institution's
// token of a session, bound to the session and to the runtime's key. It
// returns nil for a call that is made for nobody.
func (g *Gateway) identify(ctx context.Context, c Caller, token, audience string, production bool, policy TextPolicy) (*User, error) {
	var (
		u   User
		err error
	)
	switch {
	case c.text != nil && token != "":
		return nil, sessionInvalid("kind")
	case c.text != nil && c.text.UserToken == "", c.text == nil && token == "":
		return nil, nil //nolint:nilnil // the call is made for nobody
	case c.text != nil:
		u, err = g.o.Text.Users.VerifySession(ctx, *c.text, policy.TokenLifetime)
	case g.o.Users == nil:
		return nil, userInvalid("unsupported")
	default:
		u, err = g.o.Users.Verify(ctx, token, BoundTo{
			DeviceID: c.id.DeviceID, AppID: c.id.AppID, EnvironmentID: c.id.EnvironmentID, Upstream: audience, Production: production,
		})
	}
	if err != nil {
		return nil, err
	}
	return &u, nil
}

// maxPerson bounds an identifier of a person in bytes, as in a token (`sub`).
const maxPerson = 256

// Approvable checks a transaction that a text session wants approved in the
// registered app (USSD-028) and returns the person who would have to approve it.
// The summary has to be one the operation accepts, as for a challenge.
//
// The token of the session names the person. Before they have one, the runtime
// does, with what the institution said of the number: all it can reach that way
// is that somebody is asked. A person the token contradicts is refused.
//
// The assurance level is not asked for. The session does not run the
// transaction yet, and the approval may be the very factor its exception needs.
func (g *Gateway) Approvable(ctx context.Context, c Caller, upstream, operation string, summary []byte, person string) (string, error) {
	if c.text == nil || g.o.Text == nil {
		return "", plxerr.New(plxerr.ChannelNotAllowed, "only a session of a text channel asks for an approval in the app")
	}
	up, err := g.o.Upstreams.Resolve(ctx, c.id.OrganizationID, c.id.EnvironmentID, upstream)
	if err != nil {
		return "", err //nolint:wrapcheck // a domain error
	}
	op, ok := up.Operation(operation)
	if !ok || op.Transaction == nil {
		return "", refused("the upstream has no such transaction")
	}
	if _, err := parseSummary(summary, *op.Transaction); err != nil {
		return "", err
	}
	policy, err := g.o.Text.Policy(ctx, c.id.AppID, c.id.EnvironmentID, c.text.Channel)
	if err != nil {
		return "", err
	}
	u, err := g.identify(ctx, c, "", "", false, policy)
	switch {
	case err != nil:
		return "", err
	case u != nil && person != "" && person != u.Subject:
		return "", sessionInvalid("sub")
	case u != nil:
		return u.Subject, nil
	case len(person) > maxPerson:
		return "", plxerr.New(plxerr.LimitExceeded, "the identifier of a person has at most %d bytes", maxPerson)
	}
	return person, nil
}

func sessionInvalid(check string) error {
	return plxerr.New(plxerr.SessionTokenInvalid, "session token failed check %q", check)
}

// VerifySession checks the token an institution issued for a person on a text
// channel and returns the person (USSD-022). It must verify with the provider
// the environment has registered, name the key of the runtime that presents it
// (`cnf.jkt`, RFC 7800) and the session (`sid`), live no longer than lifetime
// and not have ended. Every failed check is SessionTokenInvalid and names the
// check, never the value.
func (x *Exchanger) VerifySession(ctx context.Context, s TextSession, lifetime time.Duration) (User, error) {
	idp, err := x.Providers(ctx, s.OrganizationID, s.EnvironmentID)
	if err != nil {
		return User{}, err
	}
	claims, expires, err := x.verify(ctx, idp, s.UserToken)
	if err != nil {
		var e *plxerr.Error
		if errors.As(err, &e) && e.Code == plxerr.UserTokenInvalid {
			return User{}, plxerr.New(plxerr.SessionTokenInvalid, "the token of the session was refused: %s", e.Message)
		}
		return User{}, err
	}
	issued, ok := numericDate(claims["iat"])
	switch {
	case !ok:
		return User{}, sessionInvalid("iat")
	case lifetime <= 0 || expires.Sub(issued) > lifetime:
		return User{}, sessionInvalid("lifetime")
	case !expires.After(x.now()):
		// The clock skew a host's token is allowed is not given here: it
		// could be half the life of this one.
		return User{}, sessionInvalid("exp")
	}
	cnf, _ := claims["cnf"].(map[string]any)
	jkt, _ := cnf["jkt"].(string)
	if s.ProofThumbprint == "" || subtle.ConstantTimeCompare([]byte(jkt), []byte(s.ProofThumbprint)) != 1 {
		return User{}, sessionInvalid("cnf")
	}
	if sid, _ := claims["sid"].(string); s.SessionID == "" || sid != s.SessionID {
		return User{}, sessionInvalid("sid")
	}
	return x.userOf(claims, idp), nil
}

// FunctionAccess decides for one text session what a server function may be
// told and whether it may run, by the checks of a call to an upstream.
type FunctionAccess struct {
	g *Gateway
	c Caller
	// name is the function, the audience of the call.
	name string
}

// ForFunction returns the access of a text session to a function.
func (g *Gateway) ForFunction(c Caller, name string) FunctionAccess {
	return FunctionAccess{g: g, c: c, name: name}
}

// Admit refuses a function that needs an assurance level the session lacks and
// no exception covers (USSD-026), and a token that does not hold.
func (a FunctionAccess) Admit(ctx context.Context, need string) error {
	_, err := a.person(ctx, need)
	return err
}

// UserClaims returns the verified person as JSON, or nil for one who has not
// signed in.
func (a FunctionAccess) UserClaims(ctx context.Context) ([]byte, error) {
	u, err := a.person(ctx, "")
	if err != nil || u == nil {
		return nil, err
	}
	raw, err := json.Marshal(u)
	if err != nil {
		return nil, fmt.Errorf("gateway: encode the user's claims: %w", err)
	}
	return raw, nil
}

func (a FunctionAccess) person(ctx context.Context, need string) (*User, error) {
	got, err := a.g.admit(ctx, a.c, need)
	if err != nil {
		return nil, err
	}
	user, err := a.g.identify(ctx, a.c, "", FunctionAudience(a.name), false, got.policy)
	if err != nil {
		return nil, err
	}
	return user, got.satisfied(a.c, a.c.factors(user))
}
