// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// What must never leave the package, and what stands for it.
const (
	number = "+251911234567"
	// environmentID is what Plux calls the environment the bank knows as production.
	environmentID = "0192f000-0000-7000-8000-0000000000e1"
	numberHash    = "7f3a0c55e1"
	goodPIN       = "73519"
	wrongPIN      = "90462"
	userID        = "cust-8841"
	proofKey      = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
	maxReply      = 64 << 10
)

// clock is a time the test moves.
type clock struct {
	mu sync.Mutex
	at time.Time
}

func (c *clock) Now() time.Time {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.at
}

func (c *clock) Add(d time.Duration) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.at = c.at.Add(d)
}

// recorder keeps everything a part was given, for the scrape.
type recorder struct {
	mu   sync.Mutex
	seen bytes.Buffer
}

func (r *recorder) Write(p []byte) (int, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.seen.Write(p)
}

func (r *recorder) String() string {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.seen.String()
}

// sharedCache is a cache that can be away and that remembers what it was given.
type sharedCache struct {
	*cache.Memory

	recorder

	fail sync.Map // the names of the calls that fail
}

var errAway = errors.New("the cache is away")

func (c *sharedCache) away(call string) error {
	if _, ok := c.fail.Load(call); ok {
		return errAway
	}
	return nil
}

func (c *sharedCache) Get(ctx context.Context, key string) ([]byte, bool, error) {
	if err := c.away("get"); err != nil {
		return nil, false, err
	}
	return c.Memory.Get(ctx, key)
}

func (c *sharedCache) Delete(ctx context.Context, key string) error {
	if err := c.away("delete"); err != nil {
		return err
	}
	return c.Memory.Delete(ctx, key)
}

func (c *sharedCache) CompareAndSwap(ctx context.Context, key string, old, value []byte, ttl time.Duration) (bool, error) {
	if err := c.away("swap"); err != nil {
		return false, err
	}
	_, _ = fmt.Fprintf(c, "%s=%s\n", key, value)
	return c.Memory.CompareAndSwap(ctx, key, old, value, ttl)
}

// auditor keeps the records and can refuse one kind of them.
type auditor struct {
	mu      sync.Mutex
	records []session.Record
	refuse  session.Event
}

func (a *auditor) Record(ctx context.Context, r session.Record) error {
	if err := ctx.Err(); err != nil {
		return err
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	if r.Event == a.refuse {
		return errors.New("the log is away")
	}
	a.records = append(a.records, r)
	return nil
}

// events are the kinds that were recorded, with their details.
func (a *auditor) events() []string {
	a.mu.Lock()
	defer a.mu.Unlock()
	var out []string
	for _, r := range a.records {
		out = append(out, strings.TrimPrefix(string(r.Event), "ussd.")+" "+r.Detail)
	}
	return out
}

func (a *auditor) count(e session.Event) int {
	a.mu.Lock()
	defer a.mu.Unlock()
	n := 0
	for _, r := range a.records {
		if r.Event == e {
			n++
		}
	}
	return n
}

// registry is what the app has registered.
type registry struct {
	key        session.SealingKey
	exceptions []session.Exception
	limits     []session.RiskLimit
	err        error
}

func (r *registry) SealingKey(context.Context, session.App) (session.SealingKey, error) {
	return r.key, r.err
}

func (r *registry) Exceptions(context.Context, session.App) ([]session.Exception, error) {
	return r.exceptions, r.err
}

func (r *registry) RiskLimits(context.Context, session.App) ([]session.RiskLimit, error) {
	return r.limits, r.err
}

// operator answers SIM-swap queries.
type operator struct {
	mu    sync.Mutex
	swap  adapter.SIMSwap
	err   error
	asked int
}

func (o *operator) SIMSwap(context.Context, string) (adapter.SIMSwap, error) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.asked++
	return o.swap, o.err
}

// challenges numbers the challenges it opens.
type challenges struct {
	mu  sync.Mutex
	n   int
	err error
	// none answers with no challenge.
	none bool
	// before runs first, such as to make something fail in the middle.
	before func()
}

func (c *challenges) Challenge(context.Context, textrt.Transaction) (string, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.n++
	if c.before != nil {
		c.before()
	}
	if c.err != nil || c.none {
		return "", c.err
	}
	return fmt.Sprintf("ch-%d", c.n), nil
}

type inApp struct {
	ok  bool
	err error
}

func (a inApp) Approved(_ context.Context, action session.Action) (bool, error) {
	return a.ok, a.err
}

// inAppOnce approves an action once, as the server does, and remembers what it was
// asked.
type inAppOnce struct {
	approved bool
	asked    []session.Action
}

func (a *inAppOnce) Approved(_ context.Context, action session.Action) (bool, error) {
	a.asked = append(a.asked, action)
	ok := a.approved
	a.approved = false
	return ok, nil
}

// sealer is AES-GCM with a key of the test.
type sealer struct{ aead cipher.AEAD }

func newSealer(t *testing.T) sealer {
	t.Helper()
	key := make([]byte, 32)
	_, _ = rand.Read(key)
	block, err := aes.NewCipher(key)
	if err != nil {
		t.Fatal(err)
	}
	aead, err := cipher.NewGCMWithRandomNonce(block)
	if err != nil {
		t.Fatal(err)
	}
	return sealer{aead}
}

func (s sealer) Seal(plain []byte) ([]byte, error) {
	return s.aead.Seal(nil, nil, plain, nil), nil //nolint:gosec // G407: the AEAD makes a random nonce itself
}

func (s sealer) Open(sealed []byte) ([]byte, error) { return s.aead.Open(nil, nil, sealed, nil) }

// values are the settings of the profile `standard`, with changes.
type values map[settings.Key]settings.Value

func (v values) Get(k settings.Key) settings.Value {
	if own, ok := v[k]; ok {
		return own
	}
	s, _ := settings.Lookup(k)
	out, _ := s.Defaults.For(settings.Standard)
	return out
}

// world is an installation with one app whose institution is the reference
// delegate.
type world struct {
	t          *testing.T
	clock      *clock
	server     *delegatetest.Server
	cache      *sharedCache
	auditor    *auditor
	registry   *registry
	operator   *operator
	challenges *challenges
	logs       *recorder
	deps       session.Deps
	settings   values
}

func newWorld(t *testing.T, o delegatetest.Options) *world {
	t.Helper()
	w := &world{
		t: t, clock: &clock{at: time.Date(2026, 12, 23, 9, 30, 0, 0, time.UTC)}, auditor: &auditor{},
		operator: &operator{swap: adapter.SIMSwap{Known: true}}, challenges: &challenges{}, logs: &recorder{}, settings: values{},
	}
	w.cache = &sharedCache{Memory: cache.NewMemory(w.clock.Now)}
	o.Now = w.clock.Now
	server, err := delegatetest.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	server.SetAccount(number, delegatetest.Account{PIN: goodPIN, UserID: userID, Locale: "am", User: map[string]any{"tier": 2}})
	w.server = server
	w.registry = &registry{
		key: session.SealingKey{ID: delegatetest.PINKeyID, Key: server.PINKey()},
		limits: []session.RiskLimit{{
			DataSource: "transfers", Operation: "pay", Currency: "ETB", MaxAmount: "5000.00", PerDay: 3,
		}},
	}
	outbound, err := server.Client(10 * time.Second)
	if err != nil {
		t.Fatal(err)
	}
	transport, err := delegate.NewHTTPS(server.Endpoint(), outbound, maxReply)
	if err != nil {
		t.Fatal(err)
	}
	client, err := delegate.New(delegate.Config{Transport: transport, MaxTokenLifetime: 5 * time.Minute, MaxReplyBytes: maxReply})
	if err != nil {
		t.Fatal(err)
	}
	w.deps = session.Deps{
		Delegate: client, Registry: w.registry, SIM: w.operator, Cache: w.cache, Auditor: w.auditor, Challenges: w.challenges,
		Sealer: newSealer(t), Settings: w.settings, ProofKey: proofKey, IdentifyWait: 10 * time.Second, Now: w.clock.Now,
		Logger: slog.New(slog.NewJSONHandler(w.logs, &slog.HandlerOptions{Level: slog.LevelDebug})),
	}
	return w
}

func scope(name string) session.Scope {
	return session.Scope{
		Organization: "org", App: "com.example.bank", Environment: environmentID, EnvironmentKey: "production", Session: name,
		MSISDN:     number,
		NumberHash: numberHash, Channel: "ussd", Locale: "en", Network: "63601",
	}
}

// begin opens a session.
func (w *world) begin(name string) *session.Identity {
	w.t.Helper()
	i, err := session.New(w.deps, scope(name))
	if err != nil {
		w.t.Fatal(err)
	}
	return i
}

// with changes settings before a session begins.
func (w *world) with(v values) *world {
	maps.Copy(w.settings, v)
	return w
}

func (w *world) verifications() int { return len(w.server.Requests(delegate.OpVerify)) }

// expect checks the code of an error, zero for none, and that the error says
// nothing secret. It prints no error that does. It returns the error's details, nil
// only when there has to be no error.
func expect(t *testing.T, name string, err error, want plxerr.Code) map[string]string {
	t.Helper()
	if err != nil && leaks(err.Error()) {
		t.Fatalf("%s: the error holds something secret", name)
	}
	if want == 0 {
		if err != nil {
			t.Errorf("%s: %v", name, err)
		}
		return nil
	}
	var e *plxerr.Error
	if !errors.As(err, &e) || e.Code != want {
		t.Errorf("%s: got %v, want %s", name, err, want)
		return map[string]string{}
	}
	if e.Details == nil {
		return map[string]string{}
	}
	return e.Details
}

func leaks(text string, more ...string) bool {
	for _, s := range append(more, number, number[1:], goodPIN, wrongPIN, userID) {
		if s != "" && strings.Contains(text, s) {
			return true
		}
	}
	return false
}

// pay is a transfer of an amount in birr.
func pay(amount string) textrt.Transaction {
	return textrt.Transaction{
		DataSource: "transfers", Operation: "pay",
		Summary: []byte(`{"amount":"` + amount + `","currency":"ETB","payee":"Abeba"}`),
	}
}

// token is one of a scripted institution. Nothing here checks a signature.
func token(claims map[string]any) delegate.Token {
	payload, _ := json.Marshal(claims)
	return delegate.NewToken("e30." + base64.RawURLEncoding.EncodeToString(payload) + ".c2ln")
}

// scripted is an institution that answers verify with one value.
type scripted struct {
	session.Delegate

	answer delegate.Verified
	err    error
}

func (s scripted) Verify(context.Context, delegate.Caller, delegate.Verification) (delegate.Verified, error) {
	return s.answer, s.err
}
