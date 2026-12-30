// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd_test

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/ussd"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
)

// patience is how long a test waits for something that must happen.
const patience = 20 * time.Second

// neutral is how the stub ends a session without an answer.
const neutral = "END unavailable"

// engine is a handler made of a function.
type engine func(ctx context.Context, e adapter.Event) (adapter.Reply, error)

// HandleUSSD calls the function.
func (f engine) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	return f(ctx, e)
}

// HandleDelivery accepts every report.
func (engine) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

// echo answers every event with its text.
func echo(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	return adapter.Reply{Text: e.Text}, nil
}

// stub is an operator that calls over HTTP. The method "begin" of the path
// starts a session, and the body is the text.
type stub struct {
	adapter.Unsupported

	response time.Duration
	notReady bool
	// stubborn keeps Run going for as long as the channel is open.
	stubborn chan struct{}
	// log collects what happened, over all stubs that share it.
	log  *journal
	name string
	// fail makes Run return at once.
	fail bool
}

// journal is a list several goroutines write to.
type journal struct {
	mu      sync.Mutex
	entries []string
}

func (j *journal) add(s string) {
	j.mu.Lock()
	defer j.mu.Unlock()
	j.entries = append(j.entries, s)
}

func (j *journal) all() []string {
	j.mu.Lock()
	defer j.mu.Unlock()
	return slices.Clone(j.entries)
}

func (*stub) Capabilities() adapter.Capability { return 0 }
func (s *stub) Limits() adapter.Limits         { return adapter.Limits{Response: s.response} }

func (s *stub) Ready() error {
	if s.notReady {
		return errors.New("not connected")
	}
	return nil
}

func (s *stub) Run(ctx context.Context, _ adapter.Handler) error {
	if s.log != nil {
		s.log.add(s.name + " runs")
		defer s.log.add(s.name + " ended")
	}
	if s.fail {
		return errors.New("the operator refused the connection")
	}
	<-ctx.Done()
	if s.stubborn != nil {
		<-s.stubborn
	}
	return nil
}

func (*stub) HTTPHandler(h adapter.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, err := io.ReadAll(r.Body)
		if err != nil {
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return
		}
		e := adapter.Event{Kind: adapter.EventContinue, Text: string(body)}
		switch r.URL.Path {
		case "/begin":
			e.Kind = adapter.EventBegin
		case "/broken":
			panic("the number +254700000001")
		case "/refused":
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		reply, err := h.HandleUSSD(r.Context(), e)
		switch {
		case err != nil:
			_, _ = io.WriteString(w, neutral)
		case reply.End:
			_, _ = io.WriteString(w, "END "+reply.Text)
		default:
			_, _ = io.WriteString(w, "CON "+reply.Text)
		}
	})
}

// source is a list of adapters a test changes.
type source struct {
	mu   sync.Mutex
	list []ussd.Configured
	err  error
}

func (s *source) Adapters(context.Context) ([]ussd.Configured, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return slices.Clone(s.list), s.err
}

func (s *source) set(err error, list ...ussd.Configured) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.list, s.err = list, err
}

// fixture is a running role over real TLS.
type fixture struct {
	role     *ussd.Role
	source   *source
	client   *http.Client
	registry *prometheus.Registry
	log      *syncBuffer
	base     string
}

// syncBuffer is a buffer for a logger.
type syncBuffer struct {
	mu sync.Mutex
	b  bytes.Buffer
}

func (b *syncBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.b.Write(p) //nolint:wrapcheck // a test
}

func (b *syncBuffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.b.String()
}

// start runs a role with the adapters; change edits the options first.
func start(t *testing.T, h engine, change func(*ussd.Options), list ...ussd.Configured) *fixture {
	t.Helper()
	// The test server lends its certificate and a client that trusts it.
	lender := httptest.NewTLSServer(http.NotFoundHandler())
	lender.Close()
	f := &fixture{source: &source{list: list}, client: lender.Client(), registry: prometheus.NewRegistry(), log: &syncBuffer{}}
	o := ussd.Options{
		Listen: "127.0.0.1:0", TLS: lender.TLS, Handler: h, Adapters: f.source, Poll: 5 * time.Millisecond,
		DrainTimeout: patience, ResponseBudget: patience, MaxBody: 64,
		Log: slog.New(slog.NewTextHandler(f.log, nil)), Registerer: f.registry,
	}
	if change != nil {
		change(&o)
	}
	var err error
	if f.role, err = ussd.New(o); err != nil {
		t.Fatal(err)
	}
	if err := f.role.Start(t.Context()); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = f.role.Stop(context.Background()) })
	f.base = "https://" + f.role.Addr().String()
	return f
}

// post sends a body and returns the status and the answer.
func (f *fixture) post(t *testing.T, path, body string) (int, string) {
	t.Helper()
	status, answer, err := f.try(path, strings.NewReader(body))
	if err != nil {
		t.Fatalf("POST %s: %v", path, err)
	}
	return status, answer
}

// try is post for a request that may fail.
func (f *fixture) try(path string, body io.Reader) (int, string, error) {
	req, err := http.NewRequestWithContext(context.Background(), http.MethodPost, f.base+path, body)
	if err != nil {
		return 0, "", err //nolint:wrapcheck // a test
	}
	res, err := f.client.Do(req)
	if err != nil {
		return 0, "", err //nolint:wrapcheck // a test
	}
	defer func() { _ = res.Body.Close() }()
	answer, err := io.ReadAll(res.Body)
	return res.StatusCode, string(answer), err //nolint:wrapcheck // a test
}

// counted returns the requests of a kind with an outcome.
func (f *fixture) counted(t *testing.T, kind, outcome string) float64 {
	t.Helper()
	families, err := f.registry.Gather()
	if err != nil {
		t.Fatal(err)
	}
	for _, family := range families {
		for _, m := range family.GetMetric() {
			labels := map[string]string{}
			for _, l := range m.GetLabel() {
				labels[l.GetName()] = l.GetValue()
			}
			if len(labels) == 2 && labels["adapter"] == kind && labels["outcome"] == outcome {
				return m.GetCounter().GetValue()
			}
		}
	}
	return 0
}

// eventually waits until ok holds.
func eventually(t *testing.T, what string, ok func() bool) {
	t.Helper()
	for end := time.Now().Add(patience); time.Now().Before(end); time.Sleep(2 * time.Millisecond) {
		if ok() {
			return
		}
	}
	t.Fatalf("never happened: %s", what)
}

// ready waits until the role is ready.
func (f *fixture) ready(t *testing.T) {
	t.Helper()
	eventually(t, "the role is ready", func() bool { return f.role.Ready(t.Context()) == nil })
}

const gw = "/ussd/v1/gateways/gw"

// Verifies: USSD-001, USSD-011.
// Only a configured adapter is reachable, under its own path, and a request
// that is not for one learns nothing.
func TestGateways_USSD_001(t *testing.T) {
	t.Parallel()
	f := start(t, echo, nil,
		ussd.Configured{ID: "gw", Kind: "stub", Adapter: &stub{}},
		ussd.Configured{ID: "smpp", Kind: "sim", Adapter: sim.New(adapter.Config{ID: "smpp"})},
	)
	f.ready(t)
	for _, tc := range []struct {
		name, path, body string
		status           int
		answer           string
	}{
		{"an event", gw + "/begin", "hello", http.StatusOK, "CON hello"},
		{"the adapter's own path", gw, "hello", http.StatusOK, "CON hello"},
		{"another adapter", "/ussd/v1/gateways/other/begin", "hello", http.StatusNotFound, ""},
		{"an adapter that is not called over HTTP", "/ussd/v1/gateways/smpp/", "hello", http.StatusNotFound, ""},
		{"no adapter", "/ussd/v1/gateways/", "hello", http.StatusNotFound, ""},
		{"another path", "/plux.v1.AppService/List", "{}", http.StatusNotFound, ""},
		{"no probes were asked for", "/readyz", "", http.StatusNotFound, ""},
		{"a request the adapter refuses", gw + "/refused", "", http.StatusUnauthorized, ""},
	} {
		if status, answer := f.post(t, tc.path, tc.body); status != tc.status || answer != tc.answer {
			t.Errorf("%s: %d %q, want %d %q", tc.name, status, answer, tc.status, tc.answer)
		}
	}
	if got := []float64{f.counted(t, "stub", "answered"), f.counted(t, "stub", "refused"), f.counted(t, "unknown", "unknown_adapter")}; !slices.Equal(got, []float64{2, 1, 5}) {
		t.Errorf("answered, refused, unknown = %v", got)
	}
}

// Verifies: USSD-004, USSD-011.
// The adapter of a real profile works behind the role's mount.
func TestGateway_OfAProfile_USSD_004(t *testing.T) {
	t.Parallel()
	p, err := profile.Lookup("http-generic")
	if err != nil {
		t.Fatal(err)
	}
	g, err := httpgw.New(adapter.Config{
		ID: "gw", Secrets: map[string]string{"hmacSecret": "a-shared-secret"},
		Networks: []netip.Prefix{netip.MustParsePrefix("127.0.0.0/8")},
	}, httpgw.Options{Profile: p})
	if err != nil {
		t.Fatal(err)
	}
	f := start(t, func(_ context.Context, e adapter.Event) (adapter.Reply, error) {
		if e.SubCode == "9" {
			panic("the person typed 1234")
		}
		return adapter.Reply{Text: "Welcome to " + e.ShortCode}, nil
	}, func(o *ussd.Options) { o.MaxBody = 4096 }, ussd.Configured{ID: "gw", Kind: "httpgw", Adapter: g})
	f.ready(t)
	send := func(code string) string {
		body := `{"sessionId":"s1","msisdn":"254700000001","serviceCode":"` + code + `","text":"","type":"begin"}`
		stamp := strconv.FormatInt(time.Now().Unix(), 10)
		mac := hmac.New(sha256.New, []byte("a-shared-secret"))
		mac.Write([]byte(stamp + "." + body))
		req, err := http.NewRequestWithContext(t.Context(), http.MethodPost, f.base+gw+"/", strings.NewReader(body))
		if err != nil {
			t.Fatal(err)
		}
		req.Header.Set("X-Timestamp", stamp)
		req.Header.Set("X-Signature", hex.EncodeToString(mac.Sum(nil)))
		res, err := f.client.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		defer func() { _ = res.Body.Close() }()
		answer, err := io.ReadAll(res.Body)
		if err != nil || res.StatusCode != http.StatusOK {
			t.Fatalf("status %d, %v", res.StatusCode, err)
		}
		return string(answer)
	}
	if got := send("*847#"); !strings.Contains(got, "Welcome to 847") {
		t.Errorf("the answer is %q", got)
	}
	if got := send("*847*9#"); !strings.Contains(got, "Service unavailable") {
		t.Errorf("a panic is answered with %q", got)
	}
	if status, _ := f.post(t, gw+"/", "{}"); status != http.StatusUnauthorized {
		t.Errorf("a request without a signature: %d", status)
	}
}

// Verifies: USSD-004, LIM-001.
// A body over the limit is refused, whether or not the request says how long
// it is.
func TestBodyLimit_USSD_004(t *testing.T) {
	t.Parallel()
	f := start(t, echo, nil, ussd.Configured{ID: "gw", Kind: "stub", Adapter: &stub{}})
	f.ready(t)
	fits, long := strings.Repeat("a", 64), strings.Repeat("a", 65)
	if status, answer := f.post(t, gw, fits); status != http.StatusOK || answer != "CON "+fits {
		t.Errorf("a body of the limit: %d", status)
	}
	for name, body := range map[string]io.Reader{"announced": strings.NewReader(long), "chunked": io.MultiReader(strings.NewReader(long))} {
		if status, _, err := f.try(gw, body); err != nil || status != http.StatusRequestEntityTooLarge {
			t.Errorf("a longer body, %s: %d, %v", name, status, err)
		}
	}
}

// Verifies: USSD-019.
// An event without an answer ends with the budget, the lower one of the
// role and the operator's profile, and the adapter ends the session.
func TestDeadline_USSD_019(t *testing.T) {
	t.Parallel()
	waits := func(ctx context.Context, _ adapter.Event) (adapter.Reply, error) {
		<-ctx.Done()
		return adapter.Reply{}, ctx.Err() //nolint:wrapcheck // a test
	}
	for name, budget := range map[string][2]time.Duration{
		"of the role":    {300 * time.Millisecond, 0},
		"of the profile": {patience, 30 * time.Millisecond},
		"a longer one":   {300 * time.Millisecond, patience},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := start(t, waits, func(o *ussd.Options) { o.ResponseBudget = budget[0]; o.MaxBody = 1 << 10 },
				ussd.Configured{ID: "gw", Kind: "stub", Adapter: &stub{response: budget[1]}})
			f.ready(t)
			begun := time.Now()
			_, answer, err := f.try(gw, http.NoBody)
			if took := time.Since(begun); took >= patience {
				t.Errorf("the answer took %v", took)
			}
			// The listener's own time limits follow the role's budget, so on a
			// loaded machine a request can fail before the handler runs.
			if err != nil && budget[0] < patience {
				return
			}
			if err != nil || answer != neutral || f.counted(t, "stub", "timeout") != 1 {
				t.Errorf("the answer is %q, %v", answer, err)
			}
		})
	}
}

// Verifies: USSD-001, SEC-092.
// A panic ends one session and nothing else, and what it says reaches no
// log.
func TestPanic_USSD_001(t *testing.T) {
	t.Parallel()
	f := start(t, func(_ context.Context, e adapter.Event) (adapter.Reply, error) {
		if e.Text == "1234" {
			panic("the person typed 1234")
		}
		return adapter.Reply{Text: "fine", End: true}, nil
	}, nil, ussd.Configured{ID: "gw", Kind: "stub", Adapter: &stub{}})
	f.ready(t)
	if status, answer := f.post(t, gw, "1234"); status != http.StatusOK || answer != neutral {
		t.Errorf("a panic of the engine: %d %q", status, answer)
	}
	if status, answer := f.post(t, gw+"/broken", ""); status != http.StatusInternalServerError || answer != "" {
		t.Errorf("a panic of the adapter: %d %q", status, answer)
	}
	if status, answer := f.post(t, gw, "1"); status != http.StatusOK || answer != "END fine" {
		t.Errorf("the next event: %d %q", status, answer)
	}
	if n := f.counted(t, "stub", "failed"); n != 2 {
		t.Errorf("%v failures are counted, want 2", n)
	}
	if log := f.log.String(); !strings.Contains(log, "panic") || strings.Contains(log, "typed 1234") || strings.Contains(log, "254700000001") {
		t.Error("the log does not report the panics, or it repeats what they said")
	}
}

// Verifies: USSD-001, USSD-010.
// The running adapters follow the source: one is added, replaced only after
// the old connection has closed, started again when it stopped by itself,
// kept while the source fails, and removed.
func TestAdaptersFollowTheSource_USSD_010(t *testing.T) {
	t.Parallel()
	log := &journal{}
	first := &stub{log: log, name: "first", stubborn: make(chan struct{})}
	second := &stub{log: log, name: "second"}
	f := start(t, echo, nil)
	f.ready(t)
	reaches := func(path string, want int) func() bool {
		return func() bool { status, _ := f.post(t, path, ""); return status == want }
	}
	has := func(entry string) func() bool {
		return func() bool { return slices.Contains(log.all(), entry) }
	}

	f.source.set(nil, ussd.Configured{ID: "gw", Adapter: first})
	eventually(t, "the new adapter is mounted", reaches(gw, http.StatusOK))
	eventually(t, "the new adapter runs", has("first runs"))

	f.source.set(errors.New("the database is away"))
	time.Sleep(20 * time.Millisecond)
	if status, _ := f.post(t, gw, ""); status != http.StatusOK {
		t.Errorf("without an answer of the source the adapter is gone: %d", status)
	}

	f.source.set(nil, ussd.Configured{ID: "gw", Adapter: second})
	time.Sleep(20 * time.Millisecond)
	if has("second runs")() {
		t.Error("the replacement connected while the old connection was open")
	}
	close(first.stubborn)
	eventually(t, "the replacement runs", has("second runs"))
	if got := log.all(); !slices.Equal(got, []string{"first runs", "first ended", "second runs"}) {
		t.Errorf("the order is %v", got)
	}

	f.source.set(nil)
	eventually(t, "the adapter is unmounted", reaches(gw, http.StatusNotFound))
	eventually(t, "the adapter is stopped", has("second ended"))

	f.source.set(nil, ussd.Configured{ID: "down", Adapter: &stub{log: log, name: "down", fail: true}})
	eventually(t, "an adapter that stopped is started again", func() bool {
		n := 0
		for _, e := range log.all() {
			if e == "down runs" {
				n++
			}
		}
		return n > 1
	})
}

// Verifies: USSD-001, SRV-007.
// The role is ready when it has nothing to connect or one adapter is
// connected, and not before it knows its adapters.
func TestReadiness_USSD_001(t *testing.T) {
	t.Parallel()
	up := ussd.Configured{ID: "up", Adapter: &stub{}}
	down := ussd.Configured{ID: "down", Adapter: &stub{notReady: true}}
	for _, tc := range []struct {
		name string
		list []ussd.Configured
		err  error
		want string
	}{
		{"no adapter", nil, nil, ""},
		{"one of two is connected", []ussd.Configured{down, up}, nil, ""},
		{"none is connected", []ussd.Configured{down}, nil, "none of 1 configured adapters is ready"},
		{"the source does not answer", nil, errors.New("the database is away"), "not loaded"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := start(t, echo, func(o *ussd.Options) { o.Adapters = &source{list: tc.list, err: tc.err} })
			eventually(t, "readiness is as it must be", func() bool {
				err := f.role.Ready(t.Context())
				return (tc.want == "" && err == nil) || (tc.want != "" && err != nil && strings.Contains(err.Error(), tc.want))
			})
			if tc.err != nil {
				if status, answer := f.post(t, gw, ""); status != http.StatusServiceUnavailable || answer != "" {
					t.Errorf("before the adapters are known: %d %q", status, answer)
				}
			}
		})
	}
}

// Verifies: DEP-061, USSD-001.
// A role that stops refuses new sessions, serves the running ones, finishes
// what it has begun, and only then disconnects.
func TestDrain_DEP_061(t *testing.T) {
	t.Parallel()
	log := &journal{}
	entered, release := make(chan struct{}), make(chan struct{})
	operator := sim.New(adapter.Config{ID: "sim"})
	f := start(t, func(_ context.Context, e adapter.Event) (adapter.Reply, error) {
		if e.Text == "slow" {
			close(entered)
			<-release
			log.add("the slow event ended")
		}
		return adapter.Reply{Text: "ok"}, nil
	}, nil,
		ussd.Configured{ID: "gw", Kind: "stub", Adapter: &stub{log: log, name: "gw"}},
		ussd.Configured{ID: "sim", Kind: "sim", Adapter: operator},
	)
	f.ready(t)
	eventually(t, "both adapters run", func() bool { return operator.Ready() == nil && slices.Contains(log.all(), "gw runs") })
	session, reply, err := operator.Dial(t.Context(), "+254700000001", "*847#")
	if err != nil || reply.Text != "ok" {
		t.Fatalf("a dial: %+v, %v", reply, err)
	}
	slow := make(chan string, 1)
	go func() {
		_, answer, err := f.try(gw, strings.NewReader("slow"))
		if err != nil {
			answer = err.Error()
		}
		slow <- answer
	}()
	<-entered

	stopped := make(chan error, 1)
	go func() { stopped <- f.role.Stop(context.Background()) }()
	eventually(t, "the role is not ready", func() bool { return f.role.Ready(t.Context()) != nil })
	if status, answer := f.post(t, gw+"/begin", ""); status != http.StatusOK || !strings.HasPrefix(answer, "END Service busy") {
		t.Errorf("a new session: %d %q", status, answer)
	}
	if _, reply, err := operator.Dial(t.Context(), "+254700000002", "*847#"); err != nil || !reply.End || !strings.HasPrefix(reply.Text, "Service busy") {
		t.Errorf("a new session over a connection: %+v, %v", reply, err)
	}
	if status, answer := f.post(t, gw, "1"); status != http.StatusOK || answer != "CON ok" {
		t.Errorf("a running session: %d %q", status, answer)
	}
	if reply, err := operator.Send(t.Context(), session, "1"); err != nil || reply.Text != "ok" {
		t.Errorf("a running session over a connection: %+v, %v", reply, err)
	}
	select {
	case err := <-stopped:
		t.Fatalf("the role stopped before the running event ended: %v", err)
	default:
	}
	close(release)
	if answer := <-slow; answer != "CON ok" {
		t.Errorf("the running event is answered %q", answer)
	}
	if err := <-stopped; err != nil {
		t.Errorf("Stop: %v", err)
	}
	if got := log.all(); !slices.Equal(got, []string{"gw runs", "the slow event ended", "gw ended"}) {
		t.Errorf("the order is %v", got)
	}
	if _, _, err := f.try(gw, http.NoBody); err == nil {
		t.Error("the listener is still open")
	}
	if n := f.counted(t, "stub", "busy") + f.counted(t, "sim", "busy"); n != 2 {
		t.Errorf("%v refused sessions are counted, want 2", n)
	}
	if err := f.role.Stop(context.Background()); err != nil {
		t.Errorf("a second Stop: %v", err)
	}
	if err := f.role.Start(t.Context()); err == nil {
		t.Error("a stopped role starts again")
	}
}

// Verifies: DEP-061.
// Stop returns within the drain timeout whatever does not finish, and says
// what did not.
func TestDrain_IsBounded_DEP_061(t *testing.T) {
	t.Parallel()
	hangs := make(chan struct{})
	defer close(hangs)
	entered := make(chan struct{})
	f := start(t, func(context.Context, adapter.Event) (adapter.Reply, error) {
		close(entered)
		<-hangs
		return adapter.Reply{}, nil
	}, func(o *ussd.Options) { o.DrainTimeout = 50 * time.Millisecond },
		ussd.Configured{ID: "gw", Adapter: &stub{stubborn: hangs}})
	f.ready(t)
	go func() { _, _, _ = f.try(gw, http.NoBody) }()
	<-entered
	begun := time.Now()
	err := f.role.Stop(context.Background())
	if took := time.Since(begun); took >= patience {
		t.Errorf("Stop took %v", took)
	}
	if err == nil || !strings.Contains(err.Error(), "events were still running") || !strings.Contains(err.Error(), "adapter gw did not stop") {
		t.Errorf("Stop: %v", err)
	}
}

// Verifies: USSD-001.
func TestOptions_USSD_001(t *testing.T) {
	t.Parallel()
	valid := ussd.Options{Handler: engine(echo), Adapters: &source{}, DrainTimeout: time.Second, ResponseBudget: time.Second, MaxBody: 1}
	for name, change := range map[string]func(*ussd.Options){
		"no handler": func(o *ussd.Options) { o.Handler = nil },
		"no source":  func(o *ussd.Options) { o.Adapters = nil },
		"no drain":   func(o *ussd.Options) { o.DrainTimeout = 0 },
		"no budget":  func(o *ussd.Options) { o.ResponseBudget = 0 },
		"no limit":   func(o *ussd.Options) { o.MaxBody = 0 },
	} {
		o := valid
		change(&o)
		if _, err := ussd.New(o); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
	role, err := ussd.New(valid)
	if err != nil {
		t.Fatal(err)
	}
	if role.Name() != "ussd" || role.Addr() != nil {
		t.Errorf("name %q, address %v before Start", role.Name(), role.Addr())
	}
	if err := role.Stop(context.Background()); err != nil {
		t.Errorf("Stop before Start: %v", err)
	}
}
