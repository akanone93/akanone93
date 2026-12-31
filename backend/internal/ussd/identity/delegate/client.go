// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package delegate asks an institution who a person on a text channel is
// (USSD-020, CHN-021, ADR-0126).
//
// Plux has no end-user login. Each app names an auth delegate instead, an endpoint
// of the institution or a Plux Function, that knows its customers, verifies the
// sealed PIN and issues the end-user token. This package is Plux's side of that
// contract: the messages, a client that trusts nothing in a reply beyond what the
// contract allows, and the check of an approval the institution signed for a
// transaction (USSD-027). The contract is described for institutions in
// docs/reference/ussd-auth-delegate.md, and package delegatetest implements it.
//
// The package counts no attempts and checks no claim of a token. The first belongs
// to the session's guard, the second to the gateway, which sees the token with each
// call.
//
// A Client is safe for concurrent use.
package delegate

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

// Transport carries one request of the contract to the delegate and returns the
// reply. HTTPS is one, a Plux Function another. A Transport returns after ctx ends,
// reads no more than the bound it was given, and returns errors that hold no part of the
// request or the reply.
type Transport interface {
	Do(ctx context.Context, op string, request []byte) ([]byte, error)
}

// TransportFunc is a function as a Transport.
type TransportFunc func(ctx context.Context, op string, request []byte) ([]byte, error)

// Do calls f.
func (f TransportFunc) Do(ctx context.Context, op string, request []byte) ([]byte, error) {
	return f(ctx, op, request)
}

// Config configures a Client.
type Config struct {
	Transport Transport
	// MaxTokenLifetime caps how long a token is used, whatever the institution
	// says.
	MaxTokenLifetime time.Duration
	// MaxReplyBytes bounds a reply (ussd.delegateResponseBytes, LIM-001).
	MaxReplyBytes int64
}

// Client calls one app's auth delegate.
type Client struct {
	transport   Transport
	maxLifetime time.Duration
	maxReply    int64
}

// New returns a client.
func New(c Config) (*Client, error) {
	if c.Transport == nil {
		return nil, errors.New("delegate: no transport")
	}
	if c.MaxTokenLifetime <= 0 {
		return nil, errors.New("delegate: no maximum token lifetime")
	}
	if c.MaxReplyBytes <= 0 {
		return nil, errors.New("delegate: no maximum reply size")
	}
	return &Client{transport: c.Transport, maxLifetime: c.MaxTokenLifetime, maxReply: c.MaxReplyBytes}, nil
}

// Caller says who calls, from where and with what. The number comes from an
// authenticated gateway connection, never from the person.
type Caller struct {
	private

	App, Environment, Channel, Session string
	// MSISDN is the number in E.164.
	MSISDN string
	// Locale is the session's language and Network the operator's code; either
	// may be empty.
	Locale, Network string
	// Start is the statement of the institution's own gateway that the number
	// has dialled, or empty. Only identify sends it.
	Start string
}

func (c Caller) request(op string) WireRequest {
	return WireRequest{
		V: Version, Op: op, ID: rand.Text(), App: c.App, Environment: c.Environment, Channel: c.Channel,
		Session: c.Session, MSISDN: c.MSISDN, Locale: c.Locale, Network: c.Network,
	}
}

// Verification is what verify checks.
type Verification struct {
	private

	// PIN is the envelope, bound to the caller's app, environment and session and
	// to the transaction's summary hash if there is one.
	PIN pinenv.Envelope
	// ProofKey is the RFC 7638 thumbprint of the key that will sign the gateway
	// calls. The institution binds the token to it (USSD-022).
	ProofKey string
	// Transaction is set when the PIN confirms one (USSD-027).
	Transaction *Transaction
	// Sealed stands in the place of PIN and Transaction for a session that came
	// through the institution's own gateway.
	Sealed *Sealed
}

// Sealed is a secret that the institution's own gateway has sealed, with the page
// it was typed on.
type Sealed struct {
	private

	Envelope, Statement string
	// Content and Shown are canonical, and Challenge the challenge of the page.
	Content, Shown string
	Challenge      [confirm.ChallengeSize]byte
	// ChallengeID names the challenge at the secure gateway, or is empty.
	ChallengeID string
	// Approve asks for the institution's signature over the content.
	Approve bool
}

// Transaction is what the person was shown and is about to confirm.
type Transaction struct {
	private

	ChallengeID string
	// Summary is the canonical JSON (RFC 8785) of what was shown.
	Summary []byte
}

// SummaryHash is the hash that binds a PIN and an approval to a summary.
func SummaryHash(summary []byte) []byte {
	h := sha256.Sum256(summary)
	return h[:]
}

// Identified is what the institution knows about a number.
type Identified struct {
	private

	// Known says that the number belongs to a customer. The other members except
	// Consent are empty when it does not.
	Known  bool
	UserID string
	// User is the user context as JSON values.
	User    map[string]json.RawMessage
	Consent Consent
	// Locale is the language the customer prefers, or empty.
	Locale string
	// Sealing are the values for the first secret, or nil.
	Sealing *Sealing
}

// Verified is the institution's answer to a PIN.
type Verified struct {
	private

	Outcome Outcome
	// UserID, User, Token and Lifetime are set only when Outcome is OK.
	UserID   string
	User     map[string]json.RawMessage
	Token    Token
	Lifetime time.Duration
	// AttemptsLeft is nil when the institution does not say.
	AttemptsLeft *int
	// UnlockAt is when a lock ends, or zero.
	UnlockAt time.Time
	// Approval is set when Outcome is OK and a transaction was confirmed. It is
	// not verified yet, see VerifyApproval.
	Approval *WireApproval
	// Sealing are the values for the next secret, or nil.
	Sealing *Sealing
}

// Token is an end-user token. It is kept behind a pointer because fmt does not call
// the methods of a value in an unexported field: it prints the address there, not
// the token.
type Token struct {
	private

	value *string
}

// NewToken wraps a token.
func NewToken(value string) Token { return Token{value: &value} }

// Reveal returns the token, for the header of a gateway call and nothing else.
func (t Token) Reveal() string {
	if t.value == nil {
		return ""
	}
	return *t.value
}

// Identify asks who a number belongs to. It carries no secret, so that a menu can
// open before anybody types a PIN.
func (c *Client) Identify(ctx context.Context, from Caller) (Identified, error) {
	request := from.request(OpIdentify)
	request.Start = from.Start
	reply, err := c.call(ctx, request)
	if err != nil {
		return Identified{}, err
	}
	return decodeIdentify(reply)
}

// Verify sends a sealed PIN. An outcome other than OK is no error: the caller
// decides what the person reads.
func (c *Client) Verify(ctx context.Context, from Caller, v Verification) (Verified, error) {
	request := from.request(OpVerify)
	approve := v.Transaction != nil
	if s := v.Sealed; s != nil {
		request.Secret = &WireSecret{Envelope: s.Envelope, Statement: s.Statement}
		request.Content, request.Shown, request.Challenge, request.ChallengeID = s.Content, s.Shown, confirm.Hash(s.Challenge), s.ChallengeID
		approve = s.Approve
	} else {
		request.PIN = &v.PIN
	}
	if v.ProofKey != "" {
		request.CNF = &WireCNF{JKT: v.ProofKey}
	}
	if v.Transaction != nil {
		b64 := base64.RawURLEncoding.EncodeToString
		request.Transaction = &WireTransaction{
			ChallengeID: v.Transaction.ChallengeID,
			Summary:     b64(v.Transaction.Summary),
			SummaryHash: b64(SummaryHash(v.Transaction.Summary)),
		}
	}
	reply, err := c.call(ctx, request)
	if err != nil {
		return Verified{}, err
	}
	return decodeVerify(reply, approve, c.maxLifetime)
}

// SetConsent tells the institution what the person answered.
func (c *Client) SetConsent(ctx context.Context, from Caller, granted bool) error {
	request := from.request(OpConsent)
	request.Granted = &granted
	reply, err := c.call(ctx, request)
	if err != nil {
		return err
	}
	_, err = OpenReply(authDelegate, reply)
	return err
}

func (c *Client) call(ctx context.Context, request WireRequest) ([]byte, error) {
	body, err := json.Marshal(request)
	if err != nil {
		return nil, fmt.Errorf("delegate: write the request: %w", err)
	}
	reply, err := c.transport.Do(ctx, request.Op, body)
	if err != nil {
		return nil, plxerr.Wrap(plxerr.AuthDelegateFailed, err, "the auth delegate did not answer %s", request.Op)
	}
	if int64(len(reply)) > c.maxReply {
		return nil, plxerr.New(plxerr.AuthDelegateFailed, "the auth delegate's reply is larger than %d bytes", c.maxReply)
	}
	return reply, nil
}
