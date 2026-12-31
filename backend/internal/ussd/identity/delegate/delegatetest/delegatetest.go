// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package delegatetest is a reference auth delegate: an institution's side of the
// contract in docs/reference/ussd-auth-delegate.md, for tests and the walkthrough.
//
// It is a Listener, an HTTPS server on the loopback interface that demands a client
// certificate, opens sealed PINs with its own key, accepts each nonce once, counts
// attempts, issues tokens bound to a session and a proof key, and signs approvals.
// Its accounts live in memory and it can be told to fail. It is no template for
// production: an institution keeps its keys in an HSM and its PINs as slow hashes.
//
// A Server is safe for concurrent use.
package delegatetest

import (
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

// The names of the institution's keys.
const (
	PINKeyID      = "pin-1"
	ApprovalKeyID = "approval-1"
	TokenKeyID    = "token-1"
	// Issuer is the iss claim of the tokens.
	Issuer = "https://institution.example"
)

// Account is one customer.
type Account struct {
	PIN, UserID, Locale string
	User                map[string]any
	// Outcome, when set, is the answer to the right PIN, such as
	// delegate.Expired.
	Outcome delegate.Outcome
}

// String hides the account, which holds a PIN.
func (Account) String() string { return "account:redacted" }

// GoString hides the account from %#v.
func (Account) GoString() string { return "account:redacted" }

// Options configure a Server. The zero value is usable.
type Options struct {
	// MaxAttempts is how many wrong PINs lock an account; zero means three.
	MaxAttempts int
	// LockFor is how long a lock lasts; zero means an hour.
	LockFor time.Duration
	// TokenLifetime is what expiresIn says; zero means five minutes.
	TokenLifetime time.Duration
	// Now is the clock; nil means time.Now.
	Now func() time.Time
	// Application is the name of the application at the institution's own
	// gateway. The server takes a sealed secret only when it is set.
	Application string
}

// person is an account with what happened to it.
type person struct {
	Account

	wrong       int
	lockedUntil time.Time
}

// Server is the reference delegate.
type Server struct {
	*Listener

	options  Options
	pin      *ecdh.PrivateKey
	approval *ecdsa.PrivateKey
	token    *ecdsa.PrivateKey

	mu      sync.Mutex
	people  map[string]*person
	consent map[string]delegate.Consent
	nonces  map[[pinenv.NonceSize]byte]bool
	// given are the nonces of sealed secrets that are still open, by number,
	// and starts the statements that a number has dialled.
	given, starts map[string]string
}

// New starts a server. The caller closes it.
func New(o Options) (*Server, error) {
	if o.MaxAttempts == 0 {
		o.MaxAttempts = 3
	}
	if o.LockFor == 0 {
		o.LockFor = time.Hour
	}
	if o.TokenLifetime == 0 {
		o.TokenLifetime = 5 * time.Minute
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	s := &Server{
		options: o,
		people:  map[string]*person{}, consent: map[string]delegate.Consent{},
		nonces: map[[pinenv.NonceSize]byte]bool{}, given: map[string]string{}, starts: map[string]string{},
	}
	var err error
	if s.pin, err = ecdh.P256().GenerateKey(rand.Reader); err != nil {
		return nil, fmt.Errorf("delegatetest: PIN key: %w", err)
	}
	for _, key := range []**ecdsa.PrivateKey{&s.approval, &s.token} {
		if *key, err = ecdsa.GenerateKey(elliptic.P256(), rand.Reader); err != nil {
			return nil, fmt.Errorf("delegatetest: signing key: %w", err)
		}
	}
	if s.Listener, err = NewListener(httpx.KindAuthDelegate, s.answer); err != nil {
		return nil, err
	}
	return s, nil
}

// PINKey is the key PINs are sealed to; its ID is PINKeyID.
func (s *Server) PINKey() *ecdh.PublicKey { return s.pin.PublicKey() }

// ApprovalKey verifies approvals; its ID is ApprovalKeyID.
func (s *Server) ApprovalKey() *ecdsa.PublicKey { return &s.approval.PublicKey }

// TokenKey verifies tokens; its ID is TokenKeyID.
func (s *Server) TokenKey() *ecdsa.PublicKey { return &s.token.PublicKey }

// SetAccount adds or replaces the account of a number and forgets its attempts.
func (s *Server) SetAccount(msisdn string, a Account) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.people[msisdn] = &person{Account: a}
}

// Consent is what was last said for a number.
func (s *Server) Consent(msisdn string) delegate.Consent {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.consentOf(msisdn)
}

func (s *Server) consentOf(msisdn string) delegate.Consent {
	if c, ok := s.consent[msisdn]; ok {
		return c
	}
	return delegate.ConsentUnknown
}

// Approve signs an approval as the institution would at a given time.
func (s *Server) Approve(challengeID string, summaryHash []byte, at time.Time) (delegate.WireApproval, error) {
	signedAt := at.UTC().Format(time.RFC3339)
	signature, err := sign(s.approval, delegate.ApprovalMessage(challengeID, summaryHash, signedAt))
	if err != nil {
		return delegate.WireApproval{}, err
	}
	return delegate.WireApproval{Signature: signature, KeyID: ApprovalKeyID, SignedAt: signedAt}, nil
}

// answer decides about one request.
func (s *Server) answer(body []byte) (any, error) {
	var request delegate.WireRequest
	if json.Unmarshal(body, &request) != nil {
		return nil, ErrRequest
	}
	switch request.Op {
	case delegate.OpIdentify:
		return s.identify(request), nil
	case delegate.OpVerify:
		return s.verify(request)
	case delegate.OpConsent:
		return s.setConsent(request), nil
	default:
		return nil, ErrRequest
	}
}

func (s *Server) identify(r delegate.WireRequest) delegate.WireIdentifyReply {
	s.mu.Lock()
	defer s.mu.Unlock()
	reply := delegate.WireIdentifyReply{V: delegate.Version, Consent: s.consentOf(r.MSISDN)}
	if p, ok := s.people[r.MSISDN]; ok {
		reply.Known, reply.UserID, reply.User, reply.Locale = true, p.UserID, p.User, p.Locale
	}
	if r.Start != "" {
		s.starts[r.MSISDN], reply.Sealing = r.Start, s.sealing(r.MSISDN)
	}
	return reply
}

func (s *Server) setConsent(r delegate.WireRequest) delegate.WireConsentReply {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.consent[r.MSISDN] = delegate.ConsentRefused
	if r.Granted != nil && *r.Granted {
		s.consent[r.MSISDN] = delegate.ConsentGranted
	}
	return delegate.WireConsentReply{V: delegate.Version}
}

// verify answers a PIN. An envelope that does not open, or whose nonce was seen, is
// refused without counting an attempt: it says nothing about what the person typed.
func (s *Server) verify(r delegate.WireRequest) (reply delegate.WireVerifyReply, err error) {
	reply = delegate.WireVerifyReply{V: delegate.Version, Outcome: delegate.Refused}
	s.mu.Lock()
	defer s.mu.Unlock()
	open := s.openPIN
	if r.Secret != nil {
		open = s.openSealed
		defer func() { reply.Sealing = s.sealing(r.MSISDN) }()
	}
	pin, challenge, hash, ok := open(r)
	if !ok {
		return reply, nil
	}
	defer clear(pin)
	p, ok := s.people[r.MSISDN]
	if !ok {
		reply.Outcome = delegate.Unregistered
		return reply, nil
	}
	now := s.options.Now()
	if reply.Outcome = s.check(p, pin, now); reply.Outcome != delegate.OK {
		if reply.Outcome == delegate.Wrong {
			left := s.options.MaxAttempts - p.wrong
			reply.AttemptsLeft = &left
		}
		if reply.Outcome == delegate.Locked {
			reply.UnlockAt = p.lockedUntil.UTC().Format(time.RFC3339)
		}
		return reply, nil
	}
	reply.UserID, reply.User = p.UserID, p.User
	reply.ExpiresIn = int64(s.options.TokenLifetime / time.Second)
	if reply.Token, err = s.issue(p.UserID, r, now); err != nil {
		return reply, err
	}
	if r.Transaction != nil || r.ChallengeID != "" {
		approval, err := s.Approve(challenge, hash, now)
		if err != nil {
			return reply, err
		}
		reply.Approval = &approval
	}
	return reply, nil
}

// openPIN opens an envelope of the ussd role, once.
func (s *Server) openPIN(r delegate.WireRequest) (pin []byte, challenge string, hash []byte, ok bool) {
	if hash, ok = summaryHash(r.Transaction); !ok || r.PIN == nil || r.PIN.KeyID != PINKeyID {
		return nil, "", nil, false
	}
	pin, err := pinenv.Open(*r.PIN, s.pin, pinenv.Binding{
		App: r.App, Environment: r.Environment, Session: r.Session, Nonce: r.PIN.Nonce, SummaryHash: hash,
	})
	if err != nil || s.nonces[r.PIN.Nonce] {
		return nil, "", nil, false
	}
	s.nonces[r.PIN.Nonce] = true
	if r.Transaction != nil {
		challenge = r.Transaction.ChallengeID
	}
	return pin, challenge, hash, true
}

// openSealed opens an envelope of the institution's own gateway, once. What it is
// bound to is computed from the page, never taken from the envelope.
func (s *Server) openSealed(r delegate.WireRequest) (pin []byte, challenge string, hash []byte, ok bool) {
	nonce := s.given[r.MSISDN]
	delete(s.given, r.MSISDN)
	raw, err := base64.RawURLEncoding.DecodeString(r.Challenge)
	if err != nil || len(raw) != confirm.ChallengeSize || s.options.Application == "" || nonce == "" || r.Secret.Statement == "" || s.starts[r.MSISDN] == "" {
		return nil, "", nil, false
	}
	envelope, err := sealed.Parse([]byte(r.Secret.Envelope))
	if err != nil || envelope.KeyID() != PINKeyID {
		return nil, "", nil, false
	}
	message := confirm.Signed([confirm.ChallengeSize]byte(raw), []byte(r.Content), []byte(r.Shown))
	bound := sha256.Sum256(message[:])
	pin, err = sealed.Open(envelope, s.pin, sealed.Binding{Application: s.options.Application, Session: envelope.Session(), ID: r.MSISDN[1:], Nonce: nonce, Bound: bound})
	return pin, r.ChallengeID, bound[:], err == nil
}

// sealing gives the one-time values for the next sealed secret of a number.
func (s *Server) sealing(msisdn string) *delegate.Sealing {
	s.given[msisdn] = rand.Text()
	return &delegate.Sealing{Nonce: s.given[msisdn], ID: msisdn[1:]}
}

// check compares the PIN and counts. A lock ends by itself.
func (s *Server) check(p *person, pin []byte, now time.Time) delegate.Outcome {
	if now.Before(p.lockedUntil) {
		return delegate.Locked
	}
	if subtle.ConstantTimeCompare(pin, []byte(p.PIN)) != 1 {
		p.wrong++
		if p.wrong >= s.options.MaxAttempts {
			p.wrong, p.lockedUntil = 0, now.Add(s.options.LockFor)
			return delegate.Locked
		}
		return delegate.Wrong
	}
	p.wrong = 0
	if p.Outcome != "" {
		return p.Outcome
	}
	return delegate.OK
}

// summaryHash recomputes the hash from the summary. The one in the request is for
// comparing only: an institution that trusted it would approve what it never read.
func summaryHash(t *delegate.WireTransaction) ([]byte, bool) {
	if t == nil {
		return nil, true
	}
	summary, err := base64.RawURLEncoding.DecodeString(t.Summary)
	if err != nil || t.ChallengeID == "" {
		return nil, false
	}
	hash := delegate.SummaryHash(summary)
	return hash, base64.RawURLEncoding.EncodeToString(hash) == t.SummaryHash
}

// issue makes the end-user token, a JWT bound to the session and the proof key.
func (s *Server) issue(userID string, r delegate.WireRequest, now time.Time) (string, error) {
	claims := map[string]any{
		"iss": Issuer, "sub": userID, "aud": r.App, "sid": r.Session, "jti": rand.Text(),
		"iat": now.Unix(), "exp": now.Add(s.options.TokenLifetime).Unix(),
	}
	if r.CNF != nil {
		claims["cnf"] = r.CNF
	}
	header := []byte(`{"alg":"ES256","kid":"` + TokenKeyID + `","typ":"JWT"}`)
	payload, err := json.Marshal(claims)
	if err != nil {
		return "", fmt.Errorf("delegatetest: token claims: %w", err)
	}
	b64 := base64.RawURLEncoding.EncodeToString
	signed := b64(header) + "." + b64(payload)
	signature, err := sign(s.token, []byte(signed))
	if err != nil {
		return "", err
	}
	return signed + "." + signature, nil
}

// sign returns an ES256 signature as JOSE writes it: r and s of 32 bytes each.
func sign(key *ecdsa.PrivateKey, message []byte) (string, error) {
	digest := sha256.Sum256(message)
	r, s, err := ecdsa.Sign(rand.Reader, key, digest[:])
	if err != nil {
		return "", fmt.Errorf("delegatetest: sign: %w", err)
	}
	signature := make([]byte, 64)
	r.FillBytes(signature[:32])
	s.FillBytes(signature[32:])
	return base64.RawURLEncoding.EncodeToString(signature), nil
}
