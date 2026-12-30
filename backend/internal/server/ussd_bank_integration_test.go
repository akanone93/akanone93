// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"encoding/pem"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"net/http/httputil"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"go.opentelemetry.io/otel/sdk/trace/tracetest"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/observability"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// bankScripts holds the sessions people have with Plux Bank, one per file.
//
// A line that starts with "#" is a comment. "> " starts what the person sends,
// first the dialled code, and the lines up to the next mark are the whole
// screen that answers it. "!end" says that this screen closed the session, and
// "!drop" that the network lost it. "{pin}" stands for the caller's PIN and
// "{wrong pin}" for another one, so that no PIN is written down.
var bankScripts = filepath.Join("..", "..", "..", "test", "ussd", "plux_bank")

// bankEnvironment is the environment the bank is published to. It is no
// production one.
const bankEnvironment = "staging"

// The PINs are long, so that no other number in a log or a table is taken for
// one.
const (
	bankPIN      = "739184620571"
	bankWrongPIN = "640285917328"
)

// callerPrefix starts the number of every caller; two digits follow.
const callerPrefix = "2519110077"

// bankAccounts are the numbers of the accounts that every caller has.
var bankAccounts = []string{"DE89370400440532013000", "DE02120300000000202051"}

// Verifies: CHN-001, USSD-001, USSD-002, USSD-011, USSD-020, USSD-022, USSD-027, USSD-031, USSD-032, SEC-092.
// Exit criterion X1: the app the devices run is published once, and people use
// it from any phone. The server, the gateway, the function roles and the ussd
// role run in this process; everything is set up as an administrator does it,
// and an operator's gateway calls the role over HTTPS. The customers' PINs
// reach the institution and stay in no log, no row, no cache entry and no span.
func TestPluxBankOnUSSD_X1(t *testing.T) {
	t.Parallel()
	bank := newUSSDBank(t)
	role := bank.serve(t)

	files, err := filepath.Glob(filepath.Join(bankScripts, "*.txt"))
	if err != nil || len(files) == 0 {
		t.Fatalf("no scripts in %s: %v", bankScripts, err)
	}
	for i, file := range files {
		name := strings.TrimSuffix(filepath.Base(file), ".txt")
		t.Run(name, func(t *testing.T) {
			// Each script has a caller and a bank of its own, so that none
			// depends on the ones before it.
			number := fmt.Sprintf("+%s%02d", callerPrefix, i)
			bank.institution.SetAccount(number, delegatetest.Account{PIN: bankPIN, UserID: "user-demo", Locale: "en"})
			bank.renew(t)
			role.play(t, file, number)
		})
	}

	bank.checkCalls(t)
	bank.checkInstitution(t)
	for where, log := range map[string]*logged{"the server": bank.log, "the role": role.log} {
		text := log.String()
		if text == "" {
			t.Errorf("%s logged nothing", where)
		}
		if holdsPIN([]byte(text)) {
			t.Errorf("a PIN is in the log of %s", where)
		}
		if strings.Contains(text, callerPrefix) {
			t.Errorf("a caller's number is in the log of %s", where)
		}
	}
	if n, found := role.cache.holdsPIN(); n == 0 || found {
		t.Errorf("%d cache entries were written, one with a PIN: %t", n, found)
	}
	bank.checkRows(t)
	bank.checkSpans(t, role)
}

// holdsPIN reports whether data has one of the PINs, as it is or in one of the
// forms a row or a log could give it.
func holdsPIN(data []byte) bool {
	for _, pin := range []string{bankPIN, bankWrongPIN} {
		for _, form := range []string{pin, hex.EncodeToString([]byte(pin)), base64.StdEncoding.EncodeToString([]byte(pin))} {
			if bytes.Contains(data, []byte(form)) {
				return true
			}
		}
	}
	return false
}

// withoutPIN makes text safe to print.
func withoutPIN(text string) string {
	return strings.NewReplacer(bankPIN, "{pin}", bankWrongPIN, "{wrong pin}", callerPrefix, "{number}").Replace(text)
}

// warnings are the lines above the level info, safe to print.
func (l *logged) warnings() string {
	var out strings.Builder
	for line := range strings.Lines(l.String()) {
		if strings.Contains(line, `"level":"WARN"`) || strings.Contains(line, `"level":"ERROR"`) {
			out.WriteString(withoutPIN(line))
		}
	}
	return out.String()
}

// ussdBank is Plux Bank published on a running server, with the bank behind it.
type ussdBank struct {
	st          *stack
	log         *logged
	spans       *tracetest.SpanRecorder
	server      string
	upstream    *recordingBank
	institution *delegatetest.Server
	app         registry.AppTarget
}

// newUSSDBank starts the server and publishes the bank with its functions, its
// upstreams and the identity provider that vouches for the institution's tokens.
func newUSSDBank(t *testing.T) *ussdBank {
	t.Helper()
	institution, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(institution.Close)
	upstream := newRecordingBank(t, institution)
	addr, examples, log, spans := freeAddr(t), loadExampleFunctions(t), &logged{}, tracetest.NewSpanRecorder()
	st := startStackWith(t, addr, stackOptions{
		extraYAML:    "gateway:\n  upstreamCAFile: \"" + upstream.caFile + "\"\n",
		identityHTTP: upstream.http.Client(),
		functions:    &stackFunctions{Builder: examples, Linker: examples},
		log:          log,
		spans:        spans,
	})
	project := st.project(t, "plux_bank")
	pointAtReferenceAPI(t, project, upstream.http.URL)
	st.registerUpstreams(t, project, bankEnvironment, referenceAudience)
	st.setIdentityProvider(t, bankEnvironment, gateway.IdentityProvider{
		Issuer: delegatetest.Issuer, JWKSURL: upstream.http.URL + institutionKeysPath, Audiences: []string{st.app.ID},
	})
	st.deployExampleFunctions(t, project, bankEnvironment)
	// A server runtime takes a release only through signed update metadata
	// (SEC-050), which begins with the root an operator signs offline.
	delegateControl(t, st)
	var published struct{ OK bool }
	decode(t, st.run(t, 0, "publish", "-C", project, "--env", bankEnvironment, "--promote", bankEnvironment, "--json"), &published)
	if !published.OK {
		t.Fatal("the bank was not published")
	}
	return &ussdBank{
		st: st, log: log, spans: spans, server: "http://" + addr, upstream: upstream, institution: institution,
		app: registry.AppTarget{App: st.app.ID, Environment: bankEnvironment},
	}
}

// renew gives the bank fresh accounts.
func (b *ussdBank) renew(t *testing.T) {
	t.Helper()
	api := startReferenceAPI(t, referenceAssertions{jwks: b.server + JWKSPath + "development", issuer: b.server, audience: referenceAudience})
	target, err := url.Parse(api.url)
	if err != nil {
		t.Fatal(err)
	}
	b.upstream.use(&httputil.ReverseProxy{
		Transport: api.client(t).Transport,
		Rewrite: func(r *httputil.ProxyRequest) {
			r.SetURL(target)
			r.Out.Host = r.In.Host
		},
	})
}

// configure does what an administrator does before the first call: the
// institution, the exception the app's security profile asks for, the short
// code with its route, and the operator's connection. It returns the path the
// operator calls.
func (b *ussdBank) configure(t *testing.T, secret string) string {
	t.Helper()
	ctx, st := b.st.ctx, b.st
	must := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}
	backend, err := BuildSigning(st.cfg)
	must(err)
	ids := NewIDs()
	// The stack's own service refuses an institution on this machine, as every
	// installation does.
	identities, err := registry.New(registry.Options{
		DB: st.db, Audit: audit.NewLog(ids, nil), IDs: ids, Crypter: backend, Approvals: st.svc.Approvals, Drafts: st.svc.Documents,
		Limits: func(context.Context, pgx.Tx, string, string) (limits.Set, error) { return limits.Defaults(), nil },
		Policy: httpx.Policy{AllowLoopback: true},
	})
	must(err)
	certificate, key := pemOf(t, b.institution.ClientCertificate())
	settings := registry.DelegateSettings{
		Transport: registry.TransportHTTPS, Endpoint: b.institution.Endpoint(), ServerRoots: string(b.institution.RootPEM()),
		ClientCertificate: certificate, ClientKey: key,
	}
	_, err = identities.PutDelegate(ctx, st.owner, b.app, registry.PurposeAuth, settings, 0)
	must(err)
	approval, err := b.institution.ApprovalKey().Bytes()
	must(err)
	var configured registry.Delegate
	for _, k := range []registry.NewKey{
		{Use: registry.UsePIN, KeyID: delegatetest.PINKeyID, PublicKey: b.institution.PINKey().Bytes()},
		{Use: registry.UseApproval, KeyID: delegatetest.ApprovalKeyID, PublicKey: approval},
	} {
		configured, err = identities.AddKey(ctx, st.owner, b.app, k)
		must(err)
	}
	settings.Enabled, settings.ClientKey = true, ""
	_, err = identities.PutDelegate(ctx, st.owner, b.app, registry.PurposeAuth, settings, configured.Version)
	must(err)

	// The bank's profile is `maximum`, which allows the channel only by an
	// exception that somebody else approved (USSD-026).
	exception, err := identities.RequestException(ctx, st.owner, registry.ExceptionRequest{
		App: b.app, Channel: registry.ChannelUSSD, Factors: []registry.Factor{registry.FactorSIM, registry.FactorPIN},
		AcceptUnknownSIMSwap: true, Reason: "customers without a smartphone", ExpiresAt: time.Now().AddDate(0, 0, 30),
	})
	must(err)
	_, err = st.svc.Approvals.Decide(ctx, b.member(t, "reviewer@example.com", "reviewer"), st.app.ID, exception.ApprovalRequest, "approve", "seen")
	must(err)
	if n, err := identities.Settle(ctx, st.org); err != nil || n > 1 {
		t.Fatalf("the approved exception: %d, %v", n, err)
	}

	code, err := st.svc.ShortCodes.Register(ctx, st.owner, "847", "ET", "the bank's code")
	must(err)
	_, err = st.svc.ShortCodes.Confirm(ctx, st.owner.Identity, code.ID, "contract 1")
	must(err)
	_, err = st.svc.ShortCodes.Decide(ctx, st.owner.Identity, code.ID, true, "")
	must(err)
	_, err = st.svc.ShortCodes.SetRoutes(ctx, st.owner, routing.Routes{ShortCodeID: code.ID, App: &routing.AppTarget{App: st.app.ID, Environment: bankEnvironment}})
	must(err)
	connection, err := st.svc.Connections.Create(ctx, st.owner, "http-generic", connections.Settings{
		Name: "operator", Values: map[string]string{"country": "ET"}, Secrets: map[string]string{"hmacSecret": secret}, Networks: []string{"127.0.0.1/32"},
	})
	must(err)
	_, err = st.svc.Connections.Switch(ctx, st.owner, code.ID, connection.Adapter.ID, "first connection")
	must(err)
	return connection.CallbackPath
}

// member adds a person to the organisation and signs them in.
func (b *ussdBank) member(t *testing.T, email, role string) auth.Principal {
	t.Helper()
	m, _, err := b.st.svc.Tenancy.AddMember(b.st.ctx, b.st.owner, "", email, role)
	if err != nil {
		t.Fatal(err)
	}
	id := auth.Identity{Kind: auth.KindUser, ID: m.UserID, UserID: m.UserID, Display: email, SecondFactor: true}.WithStepUp(0)
	p, err := b.st.svc.Auth.Resolve(b.st.ctx, id, b.st.org)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// pemOf writes a certificate and its key as an administrator pastes them.
func pemOf(t *testing.T, c tls.Certificate) (certificate, key string) {
	t.Helper()
	der, err := x509.MarshalPKCS8PrivateKey(c.PrivateKey)
	if err != nil {
		t.Fatal(err)
	}
	var chain bytes.Buffer
	for _, one := range c.Certificate {
		if err := pem.Encode(&chain, &pem.Block{Type: "CERTIFICATE", Bytes: one}); err != nil {
			t.Fatal(err)
		}
	}
	return chain.String(), string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: der}))
}

// serve enrols the ussd role with the request it logs, configures the channel
// and starts the role again under its identifier.
func (b *ussdBank) serve(t *testing.T) *bankRole {
	t.Helper()
	keys, database := t.TempDir(), b.database(t)
	stranger := b.startRole(t, keys, database, "")
	var request string
	within(t, "the role logs its enrolment request", func() bool { request = stranger.log.enrolment(); return request != "" })
	stranger.stop()
	enrolled, err := b.st.svc.Runtimes.Enrol(b.st.ctx, b.st.owner, runtimes.EnrolParams{
		Request: request, Name: "ussd-1", Scopes: []runtimes.Scope{{OrganizationID: b.st.org, AppID: b.st.app.ID}},
	})
	if err != nil {
		t.Fatal(err)
	}
	secret := rand.Text() + rand.Text()
	path := b.configure(t, secret)
	role := b.startRole(t, keys, database, enrolled.ID)
	role.path, role.secret = path, secret
	t.Cleanup(func() {
		if t.Failed() {
			t.Logf("what the role warned of:\n%s", role.log.warnings())
		}
	})
	within(t, "the role is ready", func() bool {
		req, err := http.NewRequestWithContext(t.Context(), http.MethodGet, role.url+"/readyz", http.NoBody)
		if err != nil {
			return false
		}
		res, err := role.client.Do(req)
		if err != nil {
			return false
		}
		_ = res.Body.Close()
		return res.StatusCode == http.StatusOK
	})
	return role
}

// within waits until f holds.
func within(t *testing.T, what string, f func() bool) {
	t.Helper()
	for deadline := time.Now().Add(30 * time.Second); !f(); time.Sleep(20 * time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("never: %s", what)
		}
	}
}

// database is the URL the role connects with: as its own restricted user where
// the test's user may act as it (DEP-063), as CI's may.
func (b *ussdBank) database(t *testing.T) string {
	t.Helper()
	plain := b.st.cfg.Database.URL.Value()
	_, _ = b.st.db.Pool().Exec(b.st.ctx, `GRANT plux_ussd TO CURRENT_USER`)
	var member bool
	err := b.st.db.Pool().QueryRow(b.st.ctx, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = 'plux_ussd'), false)`).Scan(&member)
	if err != nil {
		t.Fatal(err)
	}
	u, err := url.Parse(plain)
	if err != nil {
		t.Fatal("the test database URL is not a URL")
	}
	t.Logf("the role connects as its restricted user: %t", member)
	if member {
		q := u.Query()
		q.Set("role", "plux_ussd")
		u.RawQuery = q.Encode()
	}
	return u.String()
}

// bankRole is a running ussd role and the operator's way to it.
type bankRole struct {
	log    *logged
	cache  *recordingCache
	client *http.Client
	stop   func()
	// url is the listener, path what the operator calls there, and secret
	// what it signs its requests with.
	url, path, secret string
	sessions          int
	// typed are the answers people gave that are longer than the number of a
	// choice: PINs, account numbers and amounts.
	typed []string
}

// startRole starts a process of its own for the role, as `plux-server` does for
// a configuration with the role ussd alone, with two things replaced: the cache
// is watched, and the institution may stand on this machine.
func (b *ussdBank) startRole(t *testing.T, keys, database, id string) *bankRole {
	t.Helper()
	internal := b.st.cfg.Server.InternalTLS
	api := "https://" + b.st.cfg.Server.InternalListen
	addr := freeAddr(t)
	cfg := testConfig(t, "server:\n  roles: [ussd]\n  shutdownGrace: 5s\n"+
		// The role alone asks for a shared cache. Nothing connects to this one:
		// the process gets the watched cache below.
		"cache:\n  backend: valkey\n  valkeyURL: \"valkey://127.0.0.1:1\"\n"+
		"signing:\n  directory: \""+keys+"\"\n"+
		"ussd:\n  listen: \""+addr+"\"\n  tls: {certFile: "+internal.CertFile+", keyFile: "+internal.KeyFile+"}\n"+
		"  internalTLS: {caFile: "+internal.CAFile+", certFile: "+internal.CertFile+", keyFile: "+internal.KeyFile+"}\n"+
		"  apiURL: \""+api+"\"\n  gatewayURL: \""+api+"\"\n  databaseURL: \""+database+"\"\n  runtimeID: \""+id+"\"\n")
	authority, err := os.ReadFile(internal.CAFile)
	if err != nil {
		t.Fatal(err)
	}
	pool := x509.NewCertPool()
	pool.AppendCertsFromPEM(authority)

	r := &bankRole{log: &logged{}, cache: &recordingCache{Memory: cache.NewMemory(nil)}, url: "https://" + addr}
	r.client = &http.Client{Timeout: 30 * time.Second, Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: pool, MinVersion: tls.VersionTLS13}}}
	log := observability.NewLogger(r.log, observability.LogOptions{Level: "debug", Format: "json"})
	ctx, cancel := context.WithCancel(context.Background())
	closers := &closeStack{}
	tracer, err := newTracer(ctx, cfg, "test")
	if err != nil {
		cancel()
		t.Fatal(err)
	}
	recordSpans(tracer, b.spans)
	db, err := openUSSD(ctx, cfg, log, nil, closers)
	if err != nil {
		cancel()
		t.Fatal(err)
	}
	server, err := New(Deps{
		Config: cfg, Log: log, Metrics: observability.NewMetrics(), Tracer: tracer, Limits: limits.Defaults(), USSDDB: db, Cache: r.cache,
		InstitutionPolicy: httpx.Policy{AllowLoopback: true},
	})
	if err != nil {
		cancel()
		closers.closeAll()
		t.Fatal(err)
	}
	done := make(chan error, 1)
	go func() { done <- server.Run(ctx) }()
	r.stop = sync.OnceFunc(func() {
		cancel()
		if err := <-done; err != nil {
			t.Errorf("the role stopped: %v", err)
		}
		closers.closeAll()
	})
	t.Cleanup(r.stop)
	return r
}

// play has a person with a number go through a script.
func (r *bankRole) play(t *testing.T, file, number string) {
	t.Helper()
	data, err := os.ReadFile(file) //nolint:gosec // G304: a script of the repository.
	if err != nil {
		t.Fatal(err)
	}
	typed := strings.NewReplacer("{pin}", bankPIN, "{wrong pin}", bankWrongPIN)
	var call *bankCall
	for _, s := range parseScript(string(data)) {
		if call == nil {
			r.sessions++
			call = &bankCall{role: r, number: number, session: fmt.Sprintf("s-%d", r.sessions), code: s.key}
		}
		screen, ended := call.tell(t, typed.Replace(s.key))
		if screen != s.want || ended != s.end {
			t.Errorf("%s:%d: after %q (the session is over: %t, want %t)\n--- got\n%s\n--- want\n%s",
				filepath.Base(file), s.line, s.key, ended, s.end, withoutPIN(screen), s.want)
		}
		if ended != s.end {
			t.FailNow() // What follows would be about another session.
		}
		if s.drop {
			call.drop(t)
		}
		if ended || s.drop {
			call = nil
		}
	}
	if call != nil {
		t.Errorf("%s leaves a session open: end it with !end or !drop", filepath.Base(file))
	}
}

// scriptStep is something the person sends and the screen that answers it.
type scriptStep struct {
	line      int
	key, want string
	end, drop bool
}

// parseScript reads a script; see bankScripts.
func parseScript(text string) []scriptStep {
	var out []scriptStep
	number := 0
	for line := range strings.Lines(text) {
		number++
		line = strings.TrimRight(line, "\r\n")
		key, sent := strings.CutPrefix(line, "> ")
		switch {
		case strings.HasPrefix(line, "#"):
		case sent:
			out = append(out, scriptStep{line: number, key: key})
		case len(out) == 0:
		case line == "!end":
			out[len(out)-1].end = true
		case line == "!drop":
			out[len(out)-1].drop = true
		default:
			out[len(out)-1].want += line + "\n"
		}
	}
	for i := range out {
		out[i].want = strings.TrimRight(out[i].want, "\n")
	}
	return out
}

// bankCall is one session as the operator's gateway sees it.
type bankCall struct {
	role                  *bankRole
	number, session, code string
	sequence              int
}

// tell passes on what the person sent and returns the screen.
func (c *bankCall) tell(t *testing.T, key string) (screen string, ended bool) {
	t.Helper()
	kind, text := "continue", key
	if c.sequence == 0 {
		kind, text = "begin", ""
	} else if len(key) > 2 {
		c.role.typed = append(c.role.typed, key)
	}
	var reply struct{ Message, Action string }
	if err := json.Unmarshal(c.send(t, kind, text), &reply); err != nil {
		t.Fatalf("the reply to the gateway is not JSON")
	}
	return strings.TrimRight(reply.Message, "\n"), reply.Action == "end"
}

// drop tells that the network lost the session.
func (c *bankCall) drop(t *testing.T) {
	t.Helper()
	c.send(t, "abort", "")
}

// send makes the gateway's request, signed as its profile asks.
func (c *bankCall) send(t *testing.T, kind, text string) []byte {
	t.Helper()
	c.sequence++
	body, err := json.Marshal(map[string]any{
		"sessionId": c.session, "msisdn": c.number, "serviceCode": c.code, "text": text, "sequence": c.sequence, "type": kind,
	})
	if err != nil {
		t.Fatal(err)
	}
	req, err := http.NewRequestWithContext(t.Context(), http.MethodPost, c.role.url+c.role.path, bytes.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	stamp := strconv.FormatInt(time.Now().Unix(), 10)
	mac := hmac.New(sha256.New, []byte(c.role.secret))
	mac.Write([]byte(stamp + "."))
	mac.Write(body)
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("X-Timestamp", stamp)
	req.Header.Set("X-Signature", hex.EncodeToString(mac.Sum(nil)))
	res, err := c.role.client.Do(req)
	if err != nil {
		t.Fatalf("the role does not answer the gateway: %v", err)
	}
	defer func() { _ = res.Body.Close() }()
	out, err := io.ReadAll(res.Body)
	if err != nil || res.StatusCode != http.StatusOK {
		t.Fatalf("the role answers the gateway with %d, %v", res.StatusCode, err)
	}
	return out
}

// institutionKeysPath is where the recording bank publishes the keys of the
// institution's tokens.
const institutionKeysPath = "/institution/jwks.json"

// recordingBank stands before the bank's API and keeps what the gateway says of
// each caller. The API verifies the assertions itself (test/refapi).
type recordingBank struct {
	http   *httptest.Server
	caFile string
	keys   []byte

	mu    sync.Mutex
	next  http.Handler
	calls []assertedCall
}

// assertedCall is a request with what its assertion says.
type assertedCall struct {
	path   string
	claims struct {
		Channel, Env string
		Factors      []string
		Usr          *struct{ Sub string }
		SCA          *struct{ Method string }
	}
}

func newRecordingBank(t *testing.T, institution *delegatetest.Server) *recordingBank {
	t.Helper()
	point, err := institution.TokenKey().Bytes()
	if err != nil {
		t.Fatal(err)
	}
	b := &recordingBank{caFile: filepath.Join(t.TempDir(), "bank.pem")}
	b.keys, err = json.Marshal(map[string]any{"keys": []map[string]string{{
		"kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig", "kid": delegatetest.TokenKeyID,
		"x": base64.RawURLEncoding.EncodeToString(point[1:33]), "y": base64.RawURLEncoding.EncodeToString(point[33:]),
	}}})
	if err != nil {
		t.Fatal(err)
	}
	b.http = httptest.NewTLSServer(b)
	t.Cleanup(b.http.Close)
	authority := pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: b.http.Certificate().Raw})
	if err := os.WriteFile(b.caFile, authority, 0o600); err != nil {
		t.Fatal(err)
	}
	return b
}

func (b *recordingBank) use(next http.Handler) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.next = next
}

func (b *recordingBank) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if r.URL.Path == institutionKeysPath {
		http.ServeContent(w, r, "jwks.json", time.Time{}, bytes.NewReader(b.keys))
		return
	}
	c := assertedCall{path: r.URL.Path}
	if parts := strings.Split(r.Header.Get(gateway.AssertionHeader), "."); len(parts) == 3 {
		if payload, err := base64.RawURLEncoding.DecodeString(parts[1]); err == nil {
			_ = json.Unmarshal(payload, &c.claims)
		}
	}
	b.mu.Lock()
	b.calls = append(b.calls, c)
	next := b.next
	b.mu.Unlock()
	if next == nil {
		http.Error(w, "no bank", http.StatusServiceUnavailable)
		return
	}
	next.ServeHTTP(w, r)
}

// checkCalls checks what the bank was told of its callers.
func (b *ussdBank) checkCalls(t *testing.T) {
	t.Helper()
	b.upstream.mu.Lock()
	defer b.upstream.mu.Unlock()
	transfers := 0
	for _, c := range b.upstream.calls {
		if c.claims.Channel != gateway.ChannelUSSD || c.claims.Usr == nil {
			t.Errorf("%s: the assertion says the channel %q and names a user: %t", c.path, c.claims.Channel, c.claims.Usr != nil)
		}
		if !strings.HasSuffix(c.path, "/transfers") {
			continue
		}
		transfers++
		if c.claims.SCA == nil || c.claims.SCA.Method != "ussd-pin" {
			t.Errorf("a transfer reached the bank without the proof that the PIN confirmed it")
		}
	}
	if transfers == 0 || transfers == len(b.upstream.calls) {
		t.Errorf("the bank got %d transfers in %d calls", transfers, len(b.upstream.calls))
	}
}

// checkInstitution checks what the institution was asked: about the environment
// by the key it knows it by, and never with a PIN it could read without its key.
func (b *ussdBank) checkInstitution(t *testing.T) {
	t.Helper()
	for _, op := range []string{delegate.OpIdentify, delegate.OpVerify} {
		all := b.institution.Requests(op)
		if len(all) == 0 {
			t.Errorf("the institution got no request %s", op)
		}
		for _, raw := range all {
			var r delegate.WireRequest
			if err := json.Unmarshal(raw, &r); err != nil {
				t.Fatalf("a request %s is not JSON", op)
			}
			if r.App != b.st.app.ID || r.Environment != bankEnvironment || r.Channel != string(registry.ChannelUSSD) {
				t.Errorf("a request %s names the app %q, the environment %q and the channel %q", op, r.App, r.Environment, r.Channel)
			}
			if holdsPIN(raw) || (op == delegate.OpVerify) != (r.PIN != nil) {
				t.Errorf("a request %s has a PIN in clear, or none sealed", op)
			}
		}
	}
}

// checkRows looks for the PINs in every row of the database, with every scope
// under which rows are visible.
func (b *ussdBank) checkRows(t *testing.T) {
	t.Helper()
	approved := false
	for _, scope := range []storage.Scope{"", storage.ScopeInstallation, storage.ScopeUSSD} {
		tenant := storage.Tenant{
			OrganizationID: b.st.org, UserID: b.st.owner.UserID, Scope: scope, AppID: b.st.app.ID, EnvironmentID: b.st.environmentID(t, bankEnvironment),
		}
		err := b.st.db.InTx(b.st.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			rows, err := tx.Query(ctx, `SELECT quote_ident(tablename) FROM pg_tables WHERE schemaname = current_schema()`)
			if err != nil {
				return err
			}
			tables, err := pgx.CollectRows(rows, pgx.RowTo[string])
			if err != nil {
				return err
			}
			for _, table := range tables {
				rows, err := tx.Query(ctx, "SELECT x::text FROM "+table+" x")
				if err != nil {
					return err
				}
				all, err := pgx.CollectRows(rows, pgx.RowTo[string])
				if err != nil {
					return fmt.Errorf("%s: %w", table, err)
				}
				for _, row := range all {
					if holdsPIN([]byte(row)) {
						t.Errorf("a PIN is in a row of %s", table)
					}
					approved = approved || strings.Contains(row, "payments.transfer: challenge")
				}
			}
			return nil
		})
		if err != nil {
			t.Fatal(err)
		}
	}
	// The search saw what the sessions wrote.
	if !approved {
		t.Error("no row tells of the approved transfer")
	}
}

// checkSpans looks in every span of the server, the function roles and the role
// for what identifies a caller and for what the callers typed.
func (b *ussdBank) checkSpans(t *testing.T, role *bankRole) {
	t.Helper()
	private := append([]string{callerPrefix}, bankAccounts...)
	for _, typed := range role.typed {
		if !slices.Contains(private, typed) {
			private = append(private, typed)
		}
	}
	served := map[string]int{}
	// Those that have not ended, such as the role's open streams, count too.
	for _, span := range b.spans.Started() {
		served[span.Name()]++
		text := spanText(span)
		if holdsPIN([]byte(text)) {
			t.Errorf("a PIN is in a span %s", withoutPIN(span.Name()))
		}
		for i, value := range private {
			if strings.Contains(text, value) {
				t.Errorf("the private value %d is in a span %s", i, withoutPIN(span.Name()))
			}
		}
	}
	// The search saw the calls and the confirmations of the sessions.
	for _, procedure := range []string{
		runtimepbconnect.RuntimeGatewayServiceCallProcedure, runtimepbconnect.RuntimeGatewayServiceCreateChallengeProcedure,
	} {
		if served[procedure] == 0 {
			t.Errorf("no span of %s was recorded", procedure)
		}
	}
}

// recordingCache keeps every value that was ever written to a cache.
type recordingCache struct {
	*cache.Memory

	mu      sync.Mutex
	written [][]byte
}

func (c *recordingCache) keep(key string, value []byte) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.written = append(c.written, append([]byte(key+"\x00"), value...))
}

func (c *recordingCache) holdsPIN() (written int, found bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	for _, w := range c.written {
		found = found || holdsPIN(w)
	}
	return len(c.written), found
}

// Set records the value.
func (c *recordingCache) Set(ctx context.Context, key string, value []byte, ttl time.Duration) error {
	c.keep(key, value)
	return c.Memory.Set(ctx, key, value, ttl)
}

// SetNX records the value.
func (c *recordingCache) SetNX(ctx context.Context, key string, value []byte, ttl time.Duration) (bool, error) {
	c.keep(key, value)
	return c.Memory.SetNX(ctx, key, value, ttl)
}

// CompareAndSwap records the value.
func (c *recordingCache) CompareAndSwap(ctx context.Context, key string, old, value []byte, ttl time.Duration) (bool, error) {
	c.keep(key, value)
	return c.Memory.CompareAndSwap(ctx, key, old, value, ttl)
}

// Publish records the message.
func (c *recordingCache) Publish(ctx context.Context, channel string, message []byte) error {
	c.keep(channel, message)
	return c.Memory.Publish(ctx, channel, message)
}

// LogAppend records the entry.
func (c *recordingCache) LogAppend(ctx context.Context, log string, maxLen int64, ttl time.Duration, payload []byte) (string, error) {
	c.keep(log, payload)
	return c.Memory.LogAppend(ctx, log, maxLen, ttl, payload)
}
