// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/json"
	"io"
	"log/slog"
	"math/big"
	"net/http"
	"net/http/httptest"
	"slices"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/go-jose/go-jose/v4"
	"github.com/go-jose/go-jose/v4/jwt"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const (
	runtimeID = "runtime-1"
	sessionID = "session-1"
	issuer    = "https://bank.example"
	keyID     = "bank-1"
)

// authority is the internal CA of the installation.
type authority struct {
	cert *x509.Certificate
	key  *ecdsa.PrivateKey
	pool *x509.CertPool
}

func newKey(t *testing.T) *ecdsa.PrivateKey {
	t.Helper()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	return key
}

func newAuthority(t *testing.T) *authority {
	t.Helper()
	a := &authority{key: newKey(t), pool: x509.NewCertPool()}
	a.cert = a.sign(t, &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "internal CA"}, IsCA: true, BasicConstraintsValid: true,
		KeyUsage: x509.KeyUsageCertSign,
	}, a.key)
	a.pool.AddCert(a.cert)
	return a
}

func (a *authority) sign(t *testing.T, template *x509.Certificate, key *ecdsa.PrivateKey) *x509.Certificate {
	t.Helper()
	template.NotBefore, template.NotAfter = time.Now().Add(-time.Hour), time.Now().Add(time.Hour)
	parent := a.cert
	if parent == nil {
		parent = template
	}
	der, err := x509.CreateCertificate(rand.Reader, template, parent, &key.PublicKey, a.key)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	return cert
}

// issue returns the certificate of a role.
func (a *authority) issue(t *testing.T, name string) tls.Certificate {
	t.Helper()
	key := newKey(t)
	cert := a.sign(t, &x509.Certificate{
		SerialNumber: big.NewInt(2), Subject: pkix.Name{CommonName: name}, DNSNames: []string{"localhost"},
		KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageClientAuth, x509.ExtKeyUsageServerAuth},
	}, key)
	return tls.Certificate{Certificate: [][]byte{cert.Raw}, PrivateKey: key, Leaf: cert}
}

// registry is the registry of runtimes without a database: the same proof, the
// same certificate, the same refusal.
type registry struct {
	proof   *ecdsa.PublicKey
	jkt     string
	cert    *x509.Certificate
	revoked bool

	mu   sync.Mutex
	seen map[string]bool

	// org, app and env are what the runtime is enrolled for.
	org, app, env string
}

func refusal() error {
	return plxerr.New(plxerr.ServerRuntimeRefused, "the server runtime is not enrolled for this call")
}

func (g *registry) AuthenticateBody(_ context.Context, id string, cert *x509.Certificate, proof, procedure string, body [sha256.Size]byte) (runtimes.Runtime, error) {
	if id != runtimeID || g.revoked || cert == nil || !cert.Equal(g.cert) {
		return runtimes.Runtime{}, refusal()
	}
	claims, err := runtimeproof.Verify(proof, g.proof, runtimeproof.Expect{RuntimeID: id, Procedure: procedure, BodyHash: body[:]}, time.Now())
	if err != nil {
		return runtimes.Runtime{}, refusal()
	}
	g.mu.Lock()
	defer g.mu.Unlock()
	if g.seen[claims.ID] {
		return runtimes.Runtime{}, refusal()
	}
	g.seen[claims.ID] = true
	return runtimes.Runtime{ID: id, ProofKey: g.jkt, Session: claims.Session}, nil
}

func (g *registry) Organization(_ context.Context, _ runtimes.Runtime, appID string) (string, error) {
	if appID != g.app {
		return "", refusal()
	}
	return g.org, nil
}

func (g *registry) CheckBackend(_ context.Context, _ runtimes.Runtime, organizationID, appID, environmentID string) error {
	if organizationID != g.org || appID != g.app || environmentID != g.env {
		return refusal()
	}
	return nil
}

// functions is a function runner that answers what a test says.
type functions struct {
	answer function.Result
	err    error
	caller function.Caller
	call   function.Call
	runs   int
	// admit is what the caller's access says about a function that needs AL0,
	// and user is who the person is.
	admit error
	user  []byte

	// server is what a function that is a delegate does.
	server func(context.Context, function.ServerCall) (function.Result, error)
	mu     sync.Mutex
	served []function.ServerCall
}

func (f *functions) InvokeServer(ctx context.Context, c function.ServerCall) (function.Result, error) {
	f.mu.Lock()
	f.served = append(f.served, c)
	f.mu.Unlock()
	return f.server(ctx, c)
}

// delegated returns the calls of delegates since it was last asked.
func (f *functions) delegated() []function.ServerCall {
	f.mu.Lock()
	defer f.mu.Unlock()
	out := f.served
	f.served = nil
	return out
}

func (f *functions) Invoke(ctx context.Context, c function.Caller, call function.Call) (function.Result, error) {
	f.caller, f.call = c, call
	f.runs++
	if f.admit = c.Text.Access.Admit(ctx, "AL0"); f.admit != nil {
		return function.Result{}, f.admit
	}
	var err error
	if f.user, err = c.Text.Access.UserClaims(ctx); err != nil {
		return function.Result{}, err
	}
	return f.answer, f.err
}

// approvals keeps the actions that wait in the app, and answers what a test says.
type approvals struct {
	ok    bool
	err   error
	asked []inapp.Action
}

func (a *approvals) Approved(_ context.Context, action inapp.Action) (bool, error) {
	a.asked = append(a.asked, action)
	return a.ok, a.err
}

// seen is one request the customer's API received.
type seen struct {
	method, uri string
	header      http.Header
	body        []byte
}

// lockedBuffer is a log that several goroutines write.
type lockedBuffer struct {
	mu sync.Mutex
	b  bytes.Buffer
}

func (l *lockedBuffer) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.Write(p)
}

func (l *lockedBuffer) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.String()
}

// rig is a gateway role on a mutual-TLS listener, a customer's API behind it
// and a server runtime in front.
type rig struct {
	t   *testing.T
	ca  *authority
	log lockedBuffer

	registry  *registry
	functions *functions
	keys      signing.RuntimeKeys
	limits    limits.Set
	policy    gateway.TextPolicy
	// exceptions and approvals are what the app has registered; the rig's own
	// unless a test changes them.
	exceptions gateway.Exceptions
	approvals  gateway.ApprovalKeys

	idp      *ecdsa.PrivateKey
	approver *ecdsa.PrivateKey

	mu       sync.Mutex
	requests []seen

	url  string
	http *http.Client
	// wire may change a request after it was proven.
	wire *wire
}

// The gateway's parts that a test plays.

func (r *rig) Resolve(_ context.Context, _, _, name string) (gateway.Upstream, error) {
	if name != "bank" {
		return gateway.Upstream{}, plxerr.New(plxerr.GatewayUpstreamUnknown, "no such upstream")
	}
	return gateway.Upstream{
		ID: "u1", OrganizationID: r.registry.org, AppID: r.registry.app, EnvironmentID: r.registry.env, Name: "bank", Version: 1,
		BaseURL: r.url + "/api", Auth: gateway.Auth{Kind: gateway.AuthNone}, AllowPrivate: true, Methods: []string{"GET", "POST"},
		Operations: []gateway.Operation{
			{Name: "balance", Methods: []string{"GET"}, PathPrefix: "/accounts"},
			{Name: "note", Methods: []string{"POST"}, PathPrefix: "/notes"},
			{
				Name: "transfer", Methods: []string{"POST"}, PathPrefix: "/transfers",
				Transaction: &gateway.Transaction{Amount: "/amount", Currency: "/currency", Payee: "/to"},
			},
		},
	}, nil
}

func (*rig) Exceptions(context.Context, string, string, string) ([]gateway.Exception, error) {
	return []gateway.Exception{{
		ID: "exc-1", AppID: "app-1", EnvironmentID: "env-1", Channel: gateway.ChannelUSSD, Factors: []string{gateway.FactorSIM},
		AcceptUnknownSIM: true, Active: true, ExpiresAt: time.Now().Add(time.Hour),
	}}, nil
}

func (r *rig) ApprovalKeys(context.Context, string, string, string) ([]gateway.ApprovalKey, error) {
	return []gateway.ApprovalKey{{ID: keyID, Public: &r.approver.PublicKey}}, nil
}

func (*rig) SCAKey(context.Context, device.Identity) (device.SCAKey, error) {
	return device.SCAKey{}, plxerr.New(plxerr.ResourceNotFound, "no device in this test")
}

// newRig starts it all. edit may change the options of the handler.
func newRig(t *testing.T, edit func(*rig, *runtimegateway.Options)) *rig {
	t.Helper()
	r := &rig{
		t: t, ca: newAuthority(t), idp: newKey(t), approver: newKey(t), limits: limits.Defaults(),
		functions: &functions{answer: function.Result{Output: []byte(`{"ok":true}`)}},
		policy:    gateway.TextPolicy{TokenLifetime: 5 * time.Minute},
	}
	r.exceptions, r.approvals = r, r
	r.enrol()
	r.customer()
	o := runtimegateway.Options{
		Runtimes: r.registry, Functions: r.functions, Limits: r.limits,
		Connect: []connect.HandlerOption{connect.WithInterceptors(api.Interceptors(api.Deps{Log: slog.New(slog.NewJSONHandler(&r.log, &slog.HandlerOptions{Level: slog.LevelDebug}))})...)},
	}
	if edit != nil {
		edit(r, &o)
	}
	r.limits = o.Limits
	o.Gateway = r.gateway()
	h, err := runtimegateway.New(o)
	if err != nil {
		t.Fatal(err)
	}
	mux := http.NewServeMux()
	mux.Handle(h.Mutual())
	srv := httptest.NewUnstartedServer(mux)
	srv.EnableHTTP2 = true
	srv.Config.ErrorLog = slog.NewLogLogger(slog.NewJSONHandler(&r.log, nil), slog.LevelError)
	srv.TLS = &tls.Config{
		Certificates: []tls.Certificate{r.ca.issue(t, "gateway")}, ClientCAs: r.ca.pool,
		ClientAuth: tls.RequireAndVerifyClientCert, MinVersion: tls.VersionTLS13,
	}
	srv.StartTLS()
	t.Cleanup(srv.Close)
	r.wire = &wire{base: "https://" + srv.Listener.Addr().String()}
	return r
}

// enrol makes the keys and the certificate of the runtime.
func (r *rig) enrol() {
	r.t.Helper()
	file, err := signing.NewFile(r.t.TempDir())
	if err != nil {
		r.t.Fatal(err)
	}
	r.keys = signing.RuntimeOnly(file)
	public, err := r.keys.PublicKeys(r.t.Context())
	if err != nil {
		r.t.Fatal(err)
	}
	jkt, err := dpop.Thumbprint(public.Proof)
	if err != nil {
		r.t.Fatal(err)
	}
	cert := r.ca.issue(r.t, "ussd")
	r.registry = &registry{proof: public.Proof, jkt: jkt, cert: cert.Leaf, seen: map[string]bool{}, org: "org-1", app: "app-1", env: "env-1"}
	r.http = r.client(&cert)
}

// client is a mutual-TLS client with a certificate, or without one.
func (r *rig) client(cert *tls.Certificate) *http.Client {
	config := &tls.Config{RootCAs: r.ca.pool, ServerName: "localhost", MinVersion: tls.VersionTLS13}
	if cert != nil {
		config.Certificates = []tls.Certificate{*cert}
	}
	transport := &http.Transport{TLSClientConfig: config, ForceAttemptHTTP2: true}
	r.t.Cleanup(transport.CloseIdleConnections)
	return &http.Client{Transport: transport}
}

// customer starts the API that the gateway calls.
func (r *rig) customer() {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, q *http.Request) {
		body, _ := io.ReadAll(q.Body)
		r.mu.Lock()
		r.requests = append(r.requests, seen{method: q.Method, uri: q.RequestURI, header: q.Header.Clone(), body: body})
		r.mu.Unlock()
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusAccepted)
		_, _ = io.WriteString(w, `{"balance":"ANSWER-SECRET"}`)
	}))
	r.t.Cleanup(srv.Close)
	r.url = srv.URL
}

// received returns what reached the customer since it was last asked.
func (r *rig) received() []seen {
	r.mu.Lock()
	defer r.mu.Unlock()
	out := r.requests
	r.requests = nil
	return out
}

// gateway is the secure gateway with everything but its network faked.
func (r *rig) gateway() *gateway.Gateway {
	r.t.Helper()
	file, err := signing.NewFile(r.t.TempDir())
	if err != nil {
		r.t.Fatal(err)
	}
	tokens := signing.TokenOnly(file)
	jwks := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_ = json.NewEncoder(w).Encode(jose.JSONWebKeySet{Keys: []jose.JSONWebKey{{Key: &r.idp.PublicKey, KeyID: "k1", Algorithm: string(jose.ES256), Use: "sig"}}})
	}))
	r.t.Cleanup(jwks.Close)
	memory := cache.NewMemory(time.Now)
	users := &gateway.UserTokens{Signer: tokens, Keys: tokens.TokenKeys, Issuer: "https://plux.example"}
	exchange := &gateway.Exchanger{
		Providers: func(context.Context, string, string) (gateway.IdentityProvider, error) {
			return gateway.IdentityProvider{Issuer: issuer, JWKSURL: jwks.URL, Audiences: []string{"plux"}, ForwardClaims: []string{"sub"}}, nil
		},
		Upstreams:  r.Resolve,
		Production: func(context.Context, string) (bool, error) { return false, nil },
		Lifetime:   func(context.Context, device.Identity) (time.Duration, error) { return time.Minute, nil },
		Tokens:     users, HTTP: jwks.Client(),
	}
	gw, err := gateway.New(gateway.Options{
		Upstreams: r, Egress: gateway.NewEgress(nil, nil), Users: users,
		Assertions: &gateway.Assertions{Signer: tokens, Issuer: "https://plux.example"},
		SCA:        &gateway.SCA{Cache: memory, Keys: r, Approvals: r.approvals},
		Limits:     func(context.Context, device.Identity) (limits.Set, error) { return r.limits, nil },
		Count:      memory.Increment,
		Production: func(context.Context, string) (bool, error) { return false, nil },
		Text: &gateway.TextAccess{
			Exceptions: r.exceptions, Users: exchange,
			Policy: func(context.Context, string, string, string) (gateway.TextPolicy, error) { return r.policy, nil },
		},
	})
	if err != nil {
		r.t.Fatal(err)
	}
	return gw
}

// token is a token the institution issued for the session, which edit may
// change.
func (r *rig) token(edit func(map[string]any)) string {
	r.t.Helper()
	signer, err := jose.NewSigner(jose.SigningKey{Algorithm: jose.ES256, Key: jose.JSONWebKey{Key: r.idp, KeyID: "k1"}}, (&jose.SignerOptions{}).WithType("JWT"))
	if err != nil {
		r.t.Fatal(err)
	}
	claims := map[string]any{
		"iss": issuer, "aud": "plux", "sub": "person-7", "iat": time.Now().Unix(), "exp": time.Now().Add(2 * time.Minute).Unix(),
		"sid": sessionID, "cnf": map[string]any{"jkt": r.registry.jkt},
	}
	if edit != nil {
		edit(claims)
	}
	out, err := jwt.Signed(signer).Claims(claims).Serialize() //nolint:misspell // the go-jose API name
	if err != nil {
		r.t.Fatal(err)
	}
	return out
}

// wire sends proven requests to the listener. It is where an attacker between
// the roles, or a runtime that misbehaves, changes one.
type wire struct {
	base   string
	tamper func(*http.Request, []byte) []byte
	proofs []string
}

func (w *wire) over(next http.RoundTripper) http.RoundTripper {
	return roundTripper(func(q *http.Request) (*http.Response, error) {
		w.proofs = append(w.proofs, q.Header.Get(runtimeproof.Header))
		if w.tamper != nil {
			body, err := io.ReadAll(q.Body)
			if err != nil {
				return nil, err
			}
			body = w.tamper(q, slices.Clone(body))
			q.Body, q.ContentLength = io.NopCloser(bytes.NewReader(body)), int64(len(body))
		}
		return next.RoundTrip(q)
	})
}

type roundTripper func(*http.Request) (*http.Response, error)

func (f roundTripper) RoundTrip(q *http.Request) (*http.Response, error) { return f(q) }

// prover signs proofs with the runtime's key; at is how old they are.
type prover struct {
	keys signing.RuntimeKeys
	age  time.Duration
}

func (p prover) Proof(ctx context.Context, procedure, session string, body [sha256.Size]byte) (string, error) {
	return runtimeproof.NewProof(ctx, p.keys, runtimeproof.Claims{ //nolint:wrapcheck // a test
		RuntimeID: runtimeID, Procedure: procedure, Session: session, BodyHash: body[:],
	}, time.Now().Add(-p.age))
}

// host is the runtime's side of a session. evidence is what it has verified.
func (r *rig) host(evidence upstream.Evidence, edit func(*upstream.ClientOptions, *upstream.Session)) *upstream.Host {
	r.t.Helper()
	o := upstream.ClientOptions{HTTP: r.http, GatewayURL: r.wire.base, APIURL: r.wire.base, RuntimeID: runtimeID, Prover: prover{keys: r.keys}}
	s := upstream.Session{
		ID: sessionID, AppID: r.registry.app, EnvironmentID: r.registry.env, Channel: gateway.ChannelUSSD,
		Evidence: func(context.Context) (upstream.Evidence, error) { return evidence, nil },
	}
	if edit != nil {
		edit(&o, &s)
	}
	proven := *o.HTTP
	proven.Transport = r.wire.over(o.HTTP.Transport)
	o.HTTP = &proven
	c, err := upstream.NewClient(o)
	if err != nil {
		r.t.Fatal(err)
	}
	h, err := c.Session(s)
	if err != nil {
		r.t.Fatal(err)
	}
	return h
}

// signedIn is the evidence of a person who has entered their PIN.
func (r *rig) signedIn() upstream.Evidence {
	return upstream.Evidence{Token: delegate.NewToken(r.token(nil)), Factors: []string{gateway.FactorSIM, gateway.FactorPIN}}
}

func code(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}
