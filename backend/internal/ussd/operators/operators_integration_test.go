// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package operators_test

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/ussd"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp/smpptest"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/operators"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

const (
	hmacSecret = "canary-4f1c-hmac-secret" //nolint:gosec // a made-up value the test looks for
	rotated    = "canary-9b2e-hmac-secret" //nolint:gosec // a made-up value the test looks for
	number     = "+251911223344"
)

// world is an organisation whose connections an instance runs.
type world struct {
	*governancetest.World

	t   *testing.T
	svc *connections.Service
	set *operators.Set
	now time.Time
	log bytes.Buffer

	mu sync.Mutex
	// refuse is what the api role says to a request for secrets, and behind
	// makes it answer with an older version.
	refuse  error
	behind  int64
	fetched int
}

// ConnectionSecrets opens the secrets as the api role does.
func (w *world) ConnectionSecrets(ctx context.Context, _ runtimepb.ConnectionKind, id string) (map[string]string, int64, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.fetched++
	if w.refuse != nil {
		return nil, 0, w.refuse
	}
	m, err := w.svc.Material(ctx, id)
	return m.Config.Secrets, m.Version - w.behind, err
}

func newWorld(t *testing.T, change ...func(*operators.Options)) *world {
	t.Helper()
	w := &world{World: governancetest.New(t), t: t}
	w.now = w.Now
	var err error
	if w.svc, err = connections.New(connections.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, AllowSimulator: true, Now: w.Clock, Limits: w.Limits,
	}); err != nil {
		t.Fatal(err)
	}
	o := operators.Options{
		DB: storagetest.AsRole(t, w.DB, "plux_ussd"), Secrets: w, Limits: limits.Defaults(), AllowSimulator: true, Instance: "one",
		Policy: httpx.Policy{AllowLoopback: true}, Now: func() time.Time { return w.now }, Log: slog.New(slog.NewTextHandler(&w.log, nil)),
	}
	for _, f := range change {
		f(&o)
	}
	if w.set, err = operators.New(o); err != nil {
		t.Fatal(err)
	}
	return w
}

// create configures a connection.
func (w *world) create(profile string, in connections.Settings) connections.Created {
	w.t.Helper()
	c, err := w.svc.Create(w.t.Context(), w.Owner, profile, in)
	if err != nil {
		w.t.Fatal(err)
	}
	return c
}

// gateway is a connection an operator calls over HTTP.
func (w *world) gateway() connections.Created {
	return w.create("http-generic", connections.Settings{
		Name: "Gateway", Values: map[string]string{"sessionField": "sid", "charsGsm": "120", "country": "ET"}, Secrets: map[string]string{"hmacSecret": hmacSecret},
		Networks: []string{"192.0.2.0/24"},
	})
}

// adapters asks the set as the role does and returns what it runs.
func (w *world) adapters() map[string]adapter.Adapter {
	w.t.Helper()
	list, err := w.set.Adapters(w.t.Context())
	if err != nil {
		w.t.Fatal(err)
	}
	out := map[string]adapter.Adapter{}
	for _, c := range list {
		out[c.ID] = c.Adapter
	}
	return out
}

// says checks the status that Studio shows of a connection.
func (w *world) says(id, problem string) {
	w.t.Helper()
	var ready bool
	var got string
	var at time.Time
	if err := w.Tx(w.t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT ready, problem, at FROM ussd_adapter_status WHERE adapter_id = $1`, id).Scan(&ready, &got, &at)
	}); err != nil {
		w.t.Fatal(err)
	}
	if ready != (problem == "") || got != problem {
		w.t.Errorf("the status is %t with the problem %q, want the problem %q", ready, got, problem)
	}
	if age := w.now.Sub(at); age > time.Minute {
		w.t.Errorf("the status is %s old", age)
	}
}

// Verifies: USSD-010, USSD-002.
//
// A connection stays the same object while nothing changes. A change and a
// rotated secret bring another, one that cannot be had yet leaves the old
// one, and a disabled connection is gone. Its status says how it is.
func TestTheConnectionsFollowTheDatabase_USSD_010(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	id := w.gateway().Adapter.ID
	other := w.create("simulator", connections.Settings{Name: "Operator"}).Adapter.ID
	first := w.adapters()
	if len(first) != 2 {
		t.Fatalf("%d connections run, want 2", len(first))
	}
	w.says(id, "")
	w.now = w.now.Add(50 * time.Second)
	if again := w.adapters(); again[id] != first[id] || again[other] != first[other] || w.fetched != 1 {
		t.Errorf("a connection was built again without a change, with %d fetches of secrets", w.fetched)
	}
	w.says(id, "")
	if got := w.set.Connection(id); got.Limits.CharsGSM7 != 120 || got.Region != "ET" {
		t.Errorf("the connection is described as %+v", got)
	}

	update := func(enabled bool, version int64) {
		t.Helper()
		in := connections.Settings{Name: "Gateway", Values: map[string]string{"sessionField": "sid"}, Networks: []string{"192.0.2.0/24"}}
		if enabled {
			in.Secrets = map[string]string{"hmacSecret": rotated}
		}
		if _, err := w.svc.Update(t.Context(), w.Owner, id, in, enabled, version); err != nil {
			t.Fatal(err)
		}
	}
	update(true, 1)
	w.refuse = errors.New("the api role is away")
	if got := w.adapters(); got[id] != first[id] {
		t.Error("the connection did not go on while its secrets could not be had")
	}
	w.refuse, w.behind = nil, 1
	if got := w.adapters(); got[id] != first[id] {
		t.Error("the connection got the secrets of another version")
	}
	w.behind = 0
	second := w.adapters()
	if second[id] == first[id] || second[id] == nil || second[other] != first[other] {
		t.Error("a rotated secret changes this connection and no other")
	}
	update(false, 2)
	if got := w.adapters(); got[id] != nil || got[other] != first[other] {
		t.Error("a disabled connection still runs")
	}
	if err := w.set.Close(t.Context()); err != nil {
		t.Fatal(err)
	}
	var left int
	if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*) FROM ussd_adapter_status`).Scan(&left)
	}); err != nil || left != 0 {
		t.Errorf("%d statuses are left of an instance that stopped (%v)", left, err)
	}
	if said := w.log.String(); strings.Contains(said, hmacSecret) || strings.Contains(said, rotated) {
		t.Error("the log holds a secret")
	}
}

// Verifies: USSD-009, USSD-010, USSD-033.
//
// What cannot run says why with a code: a simulated operator where there may
// be none and secrets that are refused. A connection of an organisation the
// runtime does not serve is not its business.
func TestWhatCannotRunSaysWhy_USSD_009(t *testing.T) {
	t.Parallel()
	w := newWorld(t, func(o *operators.Options) { o.AllowSimulator = false })
	id := w.create("simulator", connections.Settings{Name: "Operator"}).Adapter.ID
	if got := w.adapters(); len(got) != 0 {
		t.Error("a simulated operator runs where it must not")
	}
	w.says(id, "simulator-off")

	called := w.gateway().Adapter.ID
	w.refuse = plxerr.New(plxerr.ServerRuntimeRefused, "no")
	w.adapters()
	var n int
	if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*) FROM ussd_adapter_status WHERE adapter_id = $1`, called).Scan(&n)
	}); err != nil || n != 0 {
		t.Errorf("the runtime speaks for a connection it does not serve: %d, %v", n, err)
	}
	w.refuse = plxerr.New(plxerr.PreconditionFailed, "no")
	w.adapters()
	w.says(called, plxerr.PreconditionFailed.String())
	w.refuse = nil
	if got := w.adapters(); got[called] == nil {
		t.Error("the connection does not run once its secrets are there")
	}
}

// events are what the sessions get of a connection.
type events struct {
	mu   sync.Mutex
	list []adapter.Event
}

func (h *events) HandleUSSD(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.list = append(h.list, e)
	return adapter.Reply{Text: "Hello"}, nil
}

func (*events) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

// post is a request of the operator, signed with a secret.
func post(h http.Handler, now time.Time, path, secret, body string) *httptest.ResponseRecorder {
	stamp := strconv.FormatInt(now.Unix(), 10)
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write([]byte(stamp + "." + body))
	r := httptest.NewRequestWithContext(context.Background(), http.MethodPost, path, strings.NewReader(body))
	r.RemoteAddr = "192.0.2.7:4711"
	r.Header.Set("X-Timestamp", stamp)
	r.Header.Set("X-Signature", hex.EncodeToString(mac.Sum(nil)))
	out := httptest.NewRecorder()
	h.ServeHTTP(out, r)
	return out
}

// Verifies: USSD-011, USSD-010.
//
// An operator reaches a connection only at the address with its secret, which
// is compared before the body is read. A session that is running goes on when
// the secret of its connection was rotated.
func TestTheAddressIsASecret_USSD_011(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	c := w.gateway()
	h := &events{}
	path := strings.TrimPrefix(c.CallbackPath, "/ussd/v1/gateways/"+c.Adapter.ID)
	begin := `{"sid": "s-1", "msisdn": "` + number + `", "code": "*847#", "text": "", "type": "begin"}`
	served := w.adapters()[c.Adapter.ID].(adapter.Served).HTTPHandler(h)
	for _, wrong := range []string{"/", "", "/" + strings.Repeat("A", 43), path + "A", "/x" + path} {
		body := &counted{Reader: strings.NewReader(begin)}
		r := httptest.NewRequestWithContext(t.Context(), http.MethodPost, "/", body)
		r.URL.Path = wrong
		out := httptest.NewRecorder()
		if served.ServeHTTP(out, r); out.Code != http.StatusNotFound || body.read {
			t.Errorf("a wrong address is answered with %d, and the body was read: %t", out.Code, body.read)
		}
	}
	if got := post(served, w.now, path, hmacSecret, begin); got.Code != http.StatusOK || len(h.list) != 1 {
		t.Fatalf("the operator got %d for %d events", got.Code, len(h.list))
	}
	if _, err := w.svc.Update(t.Context(), w.Owner, c.Adapter.ID, connections.Settings{
		Name: "Gateway", Values: map[string]string{"sessionField": "sid"}, Secrets: map[string]string{"hmacSecret": rotated}, Networks: []string{"192.0.2.0/24"},
	}, true, 1); err != nil {
		t.Fatal(err)
	}
	served = w.adapters()[c.Adapter.ID].(adapter.Served).HTTPHandler(h)
	next := strings.NewReplacer(`"text": ""`, `"text": "1"`, "begin", "continue").Replace(begin)
	if got := post(served, w.now, path, hmacSecret, next); got.Code != http.StatusUnauthorized {
		t.Errorf("the old secret is answered with %d", got.Code)
	}
	if got := post(served, w.now, path, rotated, next); got.Code != http.StatusOK || len(h.list) != 2 {
		t.Fatalf("the operator got %d for %d events", got.Code, len(h.list))
	}
	if a, b := h.list[0], h.list[1]; a.Adapter != b.Adapter || a.Session != b.Session || b.Kind != adapter.EventContinue {
		t.Error("the session is another one after the change")
	}
}

// counted says whether anybody has read it.
type counted struct {
	*strings.Reader

	read bool
}

func (c *counted) Read(p []byte) (int, error) {
	c.read = true
	return c.Reader.Read(p)
}

// Verifies: USSD-005, SEC-163.
//
// A message centre is reached at an address the installation allows and at no
// other, and the status says when it is.
func TestAMessageCentre_USSD_005(t *testing.T) {
	t.Parallel()
	server, err := smpptest.Start("plux", "s3cret88", nil)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	for name, loopback := range map[string]bool{"allowed": true, "refused": false} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, func(o *operators.Options) { o.Policy = httpx.Policy{AllowLoopback: loopback} })
			c := w.create("ethio-telecom-smpp", connections.Settings{
				Name: "Centre", Values: map[string]string{"host": "centre.example.com", "port": strconv.Itoa(server.Port()), "systemId": "plux"},
				Secrets: map[string]string{"password": "s3cret88"},
			})
			// A connection to this machine cannot be configured, so the row is
			// changed as a name that resolves to it would.
			if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
				_, err := tx.Exec(ctx, `UPDATE ussd_adapters SET values = values || '{"host": "127.0.0.1"}' WHERE id = $1`, c.Adapter.ID)
				return err
			}); err != nil {
				t.Fatal(err)
			}
			a := w.adapters()[c.Adapter.ID]
			w.says(c.Adapter.ID, "not-connected")
			if _, err := w.set.SendSMS(t.Context(), c.Adapter.ID, adapter.SMS{}); !errors.Is(err, messaging.ErrNotSent) {
				t.Errorf("a message to a connection that is not ready: %v", err)
			}
			ctx, cancel := context.WithCancel(t.Context())
			done := make(chan struct{})
			go func() { defer close(done); _ = a.Run(ctx, &events{}) }()
			for wait := 100; wait > 0 && a.Ready() != nil && (loopback || wait > 90); wait-- {
				time.Sleep(20 * time.Millisecond)
			}
			w.adapters()
			if loopback {
				w.says(c.Adapter.ID, "")
			} else {
				w.says(c.Adapter.ID, "not-connected")
			}
			cancel()
			<-done
		})
	}
}

var _ ussd.Source = (*operators.Set)(nil)

// Verifies: USSD-029.
//
// A push goes out through its connection. One that is not running was asked for
// nothing, so the push may be tried again.
func TestAPushGoesThroughItsConnection_USSD_029(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	c := w.create("simulator", connections.Settings{Name: "Operator"})
	id := c.Adapter.ID
	p := adapter.Push{MSISDN: number, ShortCode: "847", Text: "Hello", Encoding: adapter.EncodingGSM7, Reply: true}
	if _, err := w.set.Push(t.Context(), id, p); !errors.Is(err, push.ErrNotSent) {
		t.Errorf("a push through a connection that does not run failed with %v", err)
	}
	operator, ok := w.adapters()[id].(*sim.Adapter)
	if !ok {
		t.Fatal("the connection is not the simulator")
	}
	operator.Attach(&events{})
	session, err := w.set.Push(t.Context(), id, p)
	if err != nil || session == "" {
		t.Errorf("the push came to the session %q, %v", session, err)
	}
}

// Verifies: USSD-021.
//
// The connection of the institution's own gateway says that secrets come sealed,
// and for whom; no other connection does.
func TestTheOwnGatewaySealsSecrets_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	other := w.gateway().Adapter.ID
	own := w.create("plux-ussd-gateway", connections.Settings{
		Name: "Our gateway", Networks: []string{"192.0.2.0/24"},
		Values: map[string]string{"clientCertSHA256": strings.Repeat("ab", 32), "country": "ET", "confirmationPurpose": "bank.pay", "confirmationApplication": "ledger"},
	}).Adapter.ID
	if running := w.adapters(); running[own] == nil || running[other] == nil {
		t.Fatalf("the role runs %d connections, want both", len(running))
	}
	w.says(own, "")
	if got, want := w.set.Connection(own).Own, (sessions.OwnGateway{Secrets: true, Purpose: "bank.pay", Application: "ledger"}); got != want {
		t.Errorf("the own gateway is %+v, want %+v", got, want)
	}
	if got := w.set.Connection(other).Own; got != (sessions.OwnGateway{}) {
		t.Errorf("another connection is %+v", got)
	}
}
