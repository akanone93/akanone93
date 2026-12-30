// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal_test

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// runner is shared: it is immutable, and reading the schemas takes a while.
var runner = sync.OnceValues(func() (*loop.Runner, error) {
	g := uuid7.NewGenerator(time.Now, rand.Reader)
	return loop.New(func() (string, error) {
		id, err := g.New()
		return id.String(), err //nolint:wrapcheck // a test
	})
})

// world is an organisation with the starter app, a model, and a person who
// may ask it.
type world struct {
	*governancetest.World
	t      *testing.T
	docs   *document.Service
	setup  *setup.Service
	svc    *proposal.Service
	opt    proposal.Options
	ada    auth.Principal
	admin  setup.Scope
	plugin document.Plugin

	mu     sync.Mutex
	lim    map[limits.Key]int64
	queued []string
	ended  []proposal.Outcome
	called []int // the input tokens of each call
	// asked are the bodies of the calls to the provider, answer what it
	// says.
	asked  []string
	answer func(r *http.Request, body string) (status int, text string)
}

// the answers a model gives in most tests.
const (
	counter = "plugins/welcome/pages/counter.page.json"
	account = "plugins/welcome/pages/account.page.json"
	// planNode is the text on the account page.
	planNode = "01e0c450-6c00-7000-8000-00000000009b"
	newPage  = `{"kind":"final","summary":"Added a page.","operations":[{"op":"createDocument","plugin":"welcome","document":{"kind":"page","key":"counter","route":"counter","pageKind":"screen","title":"Counter","root":{"type":"Column","children":[{"id":"@hello","type":"Text","props":{"data":"Hello"}}]}}}]}`
	question = `{"kind":"need","items":["Text"]}`
)

// newWorld builds the world.
func newWorld(t *testing.T) *world {
	t.Helper()
	ctx := context.Background()
	w := &world{World: governancetest.New(t), t: t, lim: map[limits.Key]int64{}, answer: say(newPage)}
	w.Now = time.Now()
	var err error
	if w.docs, err = document.NewService(document.Options{DB: w.DB, Audit: w.Log, Tenancy: w.Tenancy, IDs: w.Gen, SnapshotDays: 90}); err != nil {
		t.Fatal(err)
	}
	var files []document.File
	for path, content := range aitest.Sample(t, "starter") {
		if !strings.HasPrefix(path, "assets/") {
			files = append(files, document.File{Path: path, Content: content})
		}
	}
	if _, err := w.docs.Import(ctx, w.Owner, w.App, "", "import", files); err != nil {
		t.Fatal(err)
	}
	plugins, err := w.docs.ListPlugins(ctx, w.Owner, w.App, storage.Cursor{}, 10)
	if err != nil || len(plugins) != 1 {
		t.Fatalf("the starter has one plugin: %v, %v", plugins, err)
	}
	w.plugin = plugins[0]
	for _, draft := range []string{"", w.plugin.ID} {
		if err := w.docs.ReleaseLock(ctx, w.Owner, w.App, draft, "import"); err != nil {
			t.Fatal(err)
		}
	}
	w.ada = w.member("ada@example.com", "developer")
	w.models()
	r, err := runner()
	if err != nil {
		t.Fatal(err)
	}
	shared := cache.NewMemory(nil)
	w.opt = proposal.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Drafts: w.docs, People: w.Auth, Models: w.setup, Runner: r, Check: check, Retention: 30 * 24 * time.Hour,
		Limits: func(context.Context, pgx.Tx, string, string) (limits.Set, error) { return w.limits(), nil },
		Logs:   shared, Notifier: shared,
		Queue: func(_ context.Context, _ pgx.Tx, _, id string) error {
			w.mu.Lock()
			defer w.mu.Unlock()
			w.queued = append(w.queued, id)
			return nil
		},
		Finished: func(o proposal.Outcome) {
			w.mu.Lock()
			defer w.mu.Unlock()
			w.ended = append(w.ended, o)
		},
		Called: func(_ time.Duration, used provider.Usage, _ error) {
			w.mu.Lock()
			defer w.mu.Unlock()
			w.called = append(w.called, used.InputTokens)
		},
		Now: w.Clock, Poll: 20 * time.Millisecond,
	}
	w.svc = w.service()
	return w
}

// service returns another process of the service.
func (w *world) service() *proposal.Service {
	w.t.Helper()
	s, err := proposal.New(w.opt)
	if err != nil {
		w.t.Fatal(err)
	}
	w.t.Cleanup(s.Close)
	return s
}

// check is the compiler's, as the server uses it.
func check(lim limits.Set) loop.Check {
	opts := compiler.DefaultOptions()
	opts.Mode, opts.Limits = compiler.Development, lim
	return loop.NewCheck(opts)
}

// models sets up two providers with a model each; the second takes over.
func (w *world) models() {
	w.t.Helper()
	ctx := context.Background()
	var err error
	w.setup, err = setup.New(setup.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Enabled: true, Limits: w.Limits,
		Local:     func(string) bool { return false },
		QueueTest: func(context.Context, pgx.Tx, string, string) error { return nil },
		Transport: func(string) http.RoundTripper { return w },
	})
	if err != nil {
		w.t.Fatal(err)
	}
	if w.admin, err = setup.Organization(w.Owner); err != nil {
		w.t.Fatal(err)
	}
	if err := w.setup.SetPolicy(ctx, w.admin, setup.PolicyAny); err != nil {
		w.t.Fatal(err)
	}
	var ids []string
	for _, key := range []string{"first", "second"} {
		p, err := w.setup.CreateProvider(ctx, w.admin, key, setup.ProviderSpec{Name: key, BaseURL: "https://" + key + ".example/v1", Enabled: true})
		if err != nil {
			w.t.Fatal(err)
		}
		m, err := w.setup.CreateModel(ctx, w.admin, p.ID, key+"-model", "", 128_000)
		if err != nil {
			w.t.Fatal(err)
		}
		ids = append(ids, m.ID)
	}
	w.exec(`UPDATE ai_models SET profile = '{"format":"strict","reports":true}', test_status = 'passed'`)
	if _, err := w.setup.SetChoice(ctx, w.admin, setup.AnyTask, ids[0], ids[1]); err != nil {
		w.t.Fatal(err)
	}
}

// exec runs a statement as the organisation.
func (w *world) exec(sql string, args ...any) {
	w.t.Helper()
	if err := w.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
}

// count returns a number from the database.
func (w *world) count(sql string, args ...any) (n int) {
	w.t.Helper()
	if err := w.Tx(context.Background(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql, args...).Scan(&n) //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	return n
}

// member adds a person with a role.
func (w *world) member(email, role string) auth.Principal {
	w.t.Helper()
	m, _, err := w.Tenancy.AddMember(context.Background(), w.Owner, "", email, role)
	if err != nil {
		w.t.Fatal(err)
	}
	p, err := w.Auth.Resolve(context.Background(), auth.Identity{Kind: auth.KindUser, ID: m.UserID, UserID: m.UserID, Display: email}, w.Org)
	if err != nil {
		w.t.Fatal(err)
	}
	return p
}

// limits returns the defaults with what a test tightened.
func (w *world) limits() limits.Set {
	w.mu.Lock()
	defer w.mu.Unlock()
	set := limits.Defaults()
	for key, value := range w.lim {
		var err error
		if set, err = set.Tighten(key, limits.ScopeOrganization, value); err != nil {
			panic(err)
		}
	}
	return set
}

// tighten lowers a limit.
func (w *world) tighten(key limits.Key, value int64) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.lim[key] = value
}

// say is a provider that always gives one answer.
func say(text string) func(*http.Request, string) (int, string) {
	return func(*http.Request, string) (int, string) { return http.StatusOK, text }
}

// each is a provider that gives one answer after the other.
func each(texts ...string) func(*http.Request, string) (int, string) {
	n := 0
	return func(*http.Request, string) (int, string) {
		n++
		if n > len(texts) {
			return http.StatusTeapot, ""
		}
		return http.StatusOK, texts[n-1]
	}
}

// says changes what the provider answers.
func (w *world) says(answer func(*http.Request, string) (int, string)) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.answer, w.asked = answer, nil
}

// calls returns the bodies of the calls since says.
func (w *world) calls() []string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return slices.Clone(w.asked)
}

// RoundTrip is the provider.
func (w *world) RoundTrip(r *http.Request) (*http.Response, error) {
	body, err := io.ReadAll(r.Body)
	if err != nil {
		return nil, err //nolint:wrapcheck // a test
	}
	w.mu.Lock()
	w.asked = append(w.asked, string(body))
	answer := w.answer
	w.mu.Unlock()
	status, text := answer(r, string(body))
	if r.Context().Err() != nil {
		return nil, r.Context().Err() //nolint:wrapcheck // a test
	}
	content, _ := json.Marshal(text)
	out := fmt.Sprintf("data: {\"choices\":[{\"delta\":{\"content\":%s},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":500,\"completion_tokens\":70}}\n\ndata: [DONE]\n\n", content)
	if status != http.StatusOK {
		out = `{"error":{"message":"no"}}`
	}
	return &http.Response{StatusCode: status, Header: http.Header{"Content-Type": {"text/event-stream"}}, Body: io.NopCloser(strings.NewReader(out)), Request: r}, nil
}

// ask is a request for a new page.
func (w *world) ask(prompt string) proposal.Ask {
	return proposal.Ask{AppID: w.App, PluginID: w.plugin.ID, Task: prompts.Page, Prompt: prompt}
}

// edit is a request about the text on the account page.
func (w *world) edit(prompt string) proposal.Ask {
	return proposal.Ask{AppID: w.App, PluginID: w.plugin.ID, Task: prompts.Edit, Prompt: prompt, Document: account, Nodes: []string{planNode}}
}

// start starts a request of ada.
func (w *world) start(a proposal.Ask) proposal.Proposal {
	w.t.Helper()
	p, err := w.svc.Start(context.Background(), w.ada, a)
	if err != nil {
		w.t.Fatal(err)
	}
	return p
}

// run runs a request and returns how it ended.
func (w *world) run(id string) proposal.Proposal {
	w.t.Helper()
	if err := w.svc.Run(context.Background(), w.Org, id); err != nil {
		w.t.Fatal(err)
	}
	return w.get(id)
}

// get reads a request of ada.
func (w *world) get(id string) proposal.Proposal {
	w.t.Helper()
	p, err := w.svc.Get(context.Background(), w.ada, id)
	if err != nil {
		w.t.Fatal(err)
	}
	return p
}

// ready starts a request and runs it to a proposal.
func (w *world) ready(a proposal.Ask) proposal.Proposal {
	w.t.Helper()
	p := w.run(w.start(a).ID)
	if p.Status != proposal.Ready {
		w.t.Fatalf("no proposal: %s %s %s %+v", p.Status, p.ErrorCode, p.ErrorMessage, p.Errors)
	}
	return p
}

// lock takes the lock of a draft for ada's tab.
func (w *world) lock(pluginID string) {
	w.t.Helper()
	if _, _, err := w.docs.AcquireLock(context.Background(), w.ada, w.App, pluginID, tab, false); err != nil {
		w.t.Fatal(err)
	}
}

// tab is ada's editing session.
const tab = "tab-1"

// document reads a document of the plugin; empty when there is none.
func (w *world) document(path string) string {
	w.t.Helper()
	d, err := w.docs.GetDocument(context.Background(), w.ada, w.App, w.plugin.ID, path)
	if errors.Is(err, plxerr.Sentinel(plxerr.ResourceNotFound)) {
		return ""
	}
	if err != nil {
		w.t.Fatal(err)
	}
	return string(d.Content)
}

// wantCode checks the code of an error.
func wantCode(t *testing.T, err error, want plxerr.Code) {
	t.Helper()
	if got, ok := plxerr.CodeOf(err); !ok || got != want {
		t.Errorf("got %v, want %s", err, want)
	}
}
