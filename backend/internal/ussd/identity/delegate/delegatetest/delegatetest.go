// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package delegatetest is a reference auth delegate: an institution's side of the
// contract in docs/reference/ussd-auth-delegate.md, for tests and the walkthrough.
//
// It is an HTTPS server on the loopback interface that demands a client
// certificate, opens sealed PINs with its own key, accepts each nonce once, counts
// attempts, issues tokens bound to a session and a proof key, and signs approvals.
// Its accounts live in memory and it can be told to fail. It is no template for
// production: an institution keeps its keys in an HSM and its PINs as slow hashes.
//
// A Server is safe for concurrent use.
package delegatetest

import (
	"bytes"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/base64"
	"encoding/json"
	"encoding/pem"
	"fmt"
	"io"
	"log"
	"math/big"
	"net/http"
	"net/http/httptest"
	"strconv"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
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
}

// Fault answers one request in place of the delegate. It returns when the response
// is complete.
type Fault func(w http.ResponseWriter, r *http.Request)

// Body answers 200 with body.
func Body(body string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, body)
	}
}

// Status answers with an HTTP status and body.
func Status(code int, body string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(code)
		_, _ = io.WriteString(w, body)
	}
}

// Redirect sends the caller to another address.
func Redirect(to string) Fault {
	return func(w http.ResponseWriter, r *http.Request) { http.Redirect(w, r, to, http.StatusTemporaryRedirect) }
}

// Drop closes the connection before a response begins.
func Drop() Fault {
	return func(http.ResponseWriter, *http.Request) { panic(http.ErrAbortHandler) }
}

// Raw writes bytes to the connection in place of an HTTP response and closes it.
func Raw(response string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		conn, _, err := http.NewResponseController(w).Hijack()
		if err != nil {
			return
		}
		_, _ = io.WriteString(conn, response)
		_ = conn.Close()
	}
}

// Hang never answers. It ends when the caller gives up or the server closes.
func Hang() Fault {
	return func(_ http.ResponseWriter, r *http.Request) { <-r.Context().Done() }
}

// person is an account with what happened to it.
type person struct {
	Account

	wrong       int
	lockedUntil time.Time
}

// Server is the reference delegate.
type Server struct {
	options     Options
	http        *httptest.Server
	certificate tls.Certificate
	pin         *ecdh.PrivateKey
	approval    *ecdsa.PrivateKey
	token       *ecdsa.PrivateKey

	mu       sync.Mutex
	people   map[string]*person
	consent  map[string]delegate.Consent
	nonces   map[[pinenv.NonceSize]byte]bool
	faults   map[string][]Fault
	requests map[string][][]byte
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
		nonces: map[[pinenv.NonceSize]byte]bool{}, faults: map[string][]Fault{}, requests: map[string][][]byte{},
	}
	var err error
	if s.pin, err = ecdh.P256().GenerateKey(rand.Reader); err != nil {
		return nil, fmt.Errorf("delegatetest: PIN key: %w", err)
	}
	var client *ecdsa.PrivateKey
	for _, key := range []**ecdsa.PrivateKey{&s.approval, &s.token, &client} {
		if *key, err = ecdsa.GenerateKey(elliptic.P256(), rand.Reader); err != nil {
			return nil, fmt.Errorf("delegatetest: signing key: %w", err)
		}
	}
	trusted, err := s.issueClientCertificate(client)
	if err != nil {
		return nil, err
	}
	s.http = httptest.NewUnstartedServer(http.HandlerFunc(s.serve))
	s.http.Config.ErrorLog = log.New(io.Discard, "", 0)
	s.http.TLS = &tls.Config{MinVersion: tls.VersionTLS12, ClientAuth: tls.RequireAndVerifyClientCert, ClientCAs: trusted}
	s.http.StartTLS()
	return s, nil
}

// issueClientCertificate makes the certificate Plux presents, and the pool that
// trusts it and nothing else. TLS checks it against the real clock.
func (s *Server) issueClientCertificate(key *ecdsa.PrivateKey) (*x509.CertPool, error) {
	now := time.Now()
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "plux"},
		NotBefore: now.Add(-time.Hour), NotAfter: now.Add(24 * time.Hour),
		KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageClientAuth},
	}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client certificate: %w", err)
	}
	leaf, err := x509.ParseCertificate(der)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client certificate: %w", err)
	}
	s.certificate = tls.Certificate{Certificate: [][]byte{der}, PrivateKey: key, Leaf: leaf}
	pool := x509.NewCertPool()
	pool.AddCert(leaf)
	return pool, nil
}

// Close stops the server, also when a request hangs.
func (s *Server) Close() {
	s.http.CloseClientConnections()
	s.http.Close()
}

// Endpoint is the address an app registers.
func (s *Server) Endpoint() string { return s.http.URL + "/plux" }

// RootPEM is the certificate that verifies the server.
func (s *Server) RootPEM() []byte {
	return pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: s.http.Certificate().Raw})
}

// ClientCertificate is the one certificate the server accepts.
func (s *Server) ClientCertificate() tls.Certificate { return s.certificate }

// Client returns the outbound client an installation would build for the endpoint,
// allowed to reach the loopback interface.
func (s *Server) Client(timeout time.Duration) (*http.Client, error) {
	config, err := httpx.ClientTLS(httpx.ClientTLSOptions{
		ServerName: "example.com", RootsPEM: s.RootPEM(), Certificate: &s.certificate,
	})
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client TLS: %w", err)
	}
	client, err := httpx.NewClient(httpx.Options{
		Destination: httpx.KindGatewayUpstream, Policy: httpx.Policy{AllowLoopback: true}, Timeout: timeout, TLS: config,
	})
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client: %w", err)
	}
	return client, nil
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

// Script makes the next requests of an operation fail, one fault each.
func (s *Server) Script(op string, faults ...Fault) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.faults[op] = append(s.faults[op], faults...)
}

// Requests returns the bodies received for an operation, faults included.
func (s *Server) Requests(op string) [][]byte {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([][]byte, 0, len(s.requests[op]))
	for _, body := range s.requests[op] {
		out = append(out, bytes.Clone(body))
	}
	return out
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

// maxRequest is more than any request of the contract takes.
const maxRequest = 64 << 10

func (s *Server) serve(w http.ResponseWriter, r *http.Request) {
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxRequest))
	if err != nil {
		http.Error(w, "the request is too large", http.StatusRequestEntityTooLarge)
		return
	}
	var request delegate.WireRequest
	if json.Unmarshal(body, &request) != nil || request.V != delegate.Version ||
		r.Method != http.MethodPost || r.Header.Get(delegate.VersionHeader) != strconv.Itoa(delegate.Version) {
		http.Error(w, "the request does not follow the contract", http.StatusBadRequest)
		return
	}
	if fault := s.record(request.Op, body); fault != nil {
		fault(w, r)
		return
	}
	var reply any
	switch request.Op {
	case delegate.OpIdentify:
		reply = s.identify(request)
	case delegate.OpVerify:
		reply, err = s.verify(request)
	case delegate.OpConsent:
		reply = s.setConsent(request)
	default:
		http.Error(w, "the operation is not known", http.StatusBadRequest)
		return
	}
	if err != nil {
		http.Error(w, "the delegate failed", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(reply)
}

// record keeps a request and takes the next fault of its operation.
func (s *Server) record(op string, body []byte) Fault {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.requests[op] = append(s.requests[op], body)
	if len(s.faults[op]) == 0 {
		return nil
	}
	next := s.faults[op][0]
	s.faults[op] = s.faults[op][1:]
	return next
}

func (s *Server) identify(r delegate.WireRequest) delegate.WireIdentifyReply {
	s.mu.Lock()
	defer s.mu.Unlock()
	reply := delegate.WireIdentifyReply{V: delegate.Version, Consent: s.consentOf(r.MSISDN)}
	if p, ok := s.people[r.MSISDN]; ok {
		reply.Known, reply.UserID, reply.User, reply.Locale = true, p.UserID, p.User, p.Locale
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
func (s *Server) verify(r delegate.WireRequest) (delegate.WireVerifyReply, error) {
	reply := delegate.WireVerifyReply{V: delegate.Version, Outcome: delegate.Refused}
	hash, ok := summaryHash(r.Transaction)
	if !ok || r.PIN == nil || r.PIN.KeyID != PINKeyID {
		return reply, nil
	}
	pin, err := pinenv.Open(*r.PIN, s.pin, pinenv.Binding{
		App: r.App, Environment: r.Environment, Session: r.Session, Nonce: r.PIN.Nonce, SummaryHash: hash,
	})
	if err != nil {
		return reply, nil //nolint:nilerr // an envelope that does not open is an outcome
	}
	defer clear(pin)

	s.mu.Lock()
	defer s.mu.Unlock()
	if s.nonces[r.PIN.Nonce] {
		return reply, nil
	}
	s.nonces[r.PIN.Nonce] = true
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
	if r.Transaction != nil {
		approval, err := s.Approve(r.Transaction.ChallengeID, hash, now)
		if err != nil {
			return reply, err
		}
		reply.Approval = &approval
	}
	return reply, nil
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
