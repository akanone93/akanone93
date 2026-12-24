// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package setup_test

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
)

// credential stands for what a provider gives its customers.
var credential = strings.Repeat("unit-test-", 3) + "0001"

type ids struct{ g *uuid7.Generator }

func (i ids) New() (string, error) {
	u, err := i.g.New()
	if err != nil {
		return "", err //nolint:wrapcheck // a test
	}
	return u.String(), nil
}

// world is a database with two organisations and the service on it.
type world struct {
	t   *testing.T
	db  *storage.DB
	ids ids
	svc *setup.Service
	opt setup.Options
	// acme and globex are organisations, installation the installation.
	acme, globex, installation setup.Scope
	acmeID, globexID           string

	mu     sync.Mutex
	queued []string
	// answer is what the fake provider says to a prompt.
	answer func(r *http.Request, prompt string) (status int, text string)
	hosts  []string
}

// RoundTrip is the fake provider.
func (w *world) RoundTrip(r *http.Request) (*http.Response, error) {
	body, err := io.ReadAll(r.Body)
	if err != nil {
		return nil, err //nolint:wrapcheck // a test
	}
	w.mu.Lock()
	answer := w.answer
	w.mu.Unlock()
	status, text := answer(r, string(body))
	content, _ := json.Marshal(text)
	out := fmt.Sprintf("data: {\"choices\":[{\"delta\":{\"content\":%s},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":7}}\n\ndata: [DONE]\n\n", content)
	if status != http.StatusOK {
		out = `{"error":{"message":"no"}}`
	}
	return &http.Response{StatusCode: status, Header: http.Header{"Content-Type": {"text/event-stream"}}, Body: io.NopCloser(strings.NewReader(out)), Request: r}, nil
}

func newWorld(t *testing.T, change func(*setup.Options)) *world {
	t.Helper()
	g := ids{g: uuid7.NewGenerator(time.Now, rand.Reader)}
	crypter, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	w := &world{t: t, db: storagetest.Open(t), ids: g, answer: capable}
	w.opt = setup.Options{
		DB: w.db, Audit: audit.NewLog(g, nil), IDs: g, Crypter: crypter, Enabled: true,
		Limits: func(context.Context, pgx.Tx, string) (limits.Set, error) { return limits.Defaults(), nil },
		Local:  func(url string) bool { return strings.HasPrefix(url, "http://ollama:11434") },
		QueueTest: func(_ context.Context, _ pgx.Tx, org, model string) error {
			w.queued = append(w.queued, org+"/"+model)
			return nil
		},
		Transport: func(host string) http.RoundTripper {
			w.mu.Lock()
			defer w.mu.Unlock()
			w.hosts = append(w.hosts, host)
			return w
		},
	}
	if change != nil {
		change(&w.opt)
	}
	if w.svc, err = setup.New(w.opt); err != nil {
		t.Fatal(err)
	}
	w.acmeID, w.acme = w.organization("acme")
	w.globexID, w.globex = w.organization("globex")
	if w.installation, err = setup.Installation(auth.Identity{Kind: auth.KindUser, ID: "root", InstallationAdmin: true, SecondFactor: true}.WithStepUp(0)); err != nil {
		t.Fatal(err)
	}
	return w
}

// organization makes an organisation and the scope of its administrator.
func (w *world) organization(key string) (string, setup.Scope) {
	w.t.Helper()
	id, err := w.ids.New()
	if err != nil {
		w.t.Fatal(err)
	}
	if _, err := w.db.Pool().Exec(context.Background(), `INSERT INTO organizations (id, key, name) VALUES ($1, $2, $2)`, storage.MustUUID(id), key); err != nil {
		w.t.Fatal(err)
	}
	sc, err := setup.Organization(auth.Principal{
		Identity: auth.Identity{Kind: auth.KindSystem, ID: "test", SecondFactor: true}, OrganizationID: id, Permissions: []auth.Permission{auth.AIManage},
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return id, sc
}

// capable is a model that does everything it is asked.
func capable(_ *http.Request, prompt string) (int, string) {
	switch {
	case strings.Contains(prompt, "image_url"):
		return http.StatusOK, "Red"
	case strings.Contains(prompt, "kind"):
		return http.StatusOK, `{"kind":"need","items":["Text"]}`
	}
	return http.StatusOK, "yes"
}

// provider adds a provider.
func (w *world) provider(sc setup.Scope, key string, spec setup.ProviderSpec) setup.Provider {
	w.t.Helper()
	spec.Name, spec.Enabled = "Provider "+key, true
	if spec.BaseURL == "" {
		spec.BaseURL = "https://" + key + ".example/v1"
	}
	p, err := w.svc.CreateProvider(context.Background(), sc, key, spec)
	if err != nil {
		w.t.Fatalf("CreateProvider(%s): %v", key, err)
	}
	return p
}

// model adds a model and runs its test.
func (w *world) model(org string, sc setup.Scope, provider, name string) setup.Model {
	w.t.Helper()
	m, err := w.svc.CreateModel(context.Background(), sc, provider, name, "", 32000)
	if err != nil {
		w.t.Fatalf("CreateModel(%s): %v", name, err)
	}
	if err := w.svc.RunTest(context.Background(), org, m.ID, schema.AnswerSchema()); err != nil {
		w.t.Fatalf("RunTest(%s): %v", name, err)
	}
	return m
}

// find returns a model as a scope sees it.
func (w *world) find(sc setup.Scope, id string) setup.Model {
	w.t.Helper()
	providers, _, err := w.svc.List(context.Background(), sc)
	if err != nil {
		w.t.Fatal(err)
	}
	for _, p := range providers {
		for _, m := range p.Models {
			if m.ID == id {
				return m
			}
		}
	}
	w.t.Fatalf("no model %s", id)
	return setup.Model{}
}

// targets asks which models do a task for an organisation.
func (w *world) targets(org string, task prompts.Task) (names []string, err error) {
	err = w.db.InTx(context.Background(), storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		all, err := w.svc.Targets(ctx, tx, org, task)
		for _, t := range all {
			names = append(names, t.Model)
		}
		return err //nolint:wrapcheck // a test
	})
	return names, err //nolint:wrapcheck // a test
}

func wantCode(t *testing.T, err error, want plxerr.Code) {
	t.Helper()
	if got, ok := plxerr.CodeOf(err); !ok || got != want {
		t.Errorf("got %v, want %s", err, want)
	}
}

// allow sets an organisation's policy.
func (w *world) allow(sc setup.Scope, p setup.Policy) {
	w.t.Helper()
	if err := w.svc.SetPolicy(context.Background(), sc, p); err != nil {
		w.t.Fatal(err)
	}
}

// Verifies: AI-001, AI-040.
func TestNothingWorksBeforeSomebodyDecides_AI_001(t *testing.T) {
	w := newWorld(t, nil)
	_, err := w.targets(w.acmeID, prompts.Page)
	wantCode(t, err, plxerr.AINotAllowed)
	w.allow(w.acme, setup.PolicyAny)
	_, err = w.targets(w.acmeID, prompts.Page)
	wantCode(t, err, plxerr.AIModelNotConfigured)

	p := w.provider(w.acme, "cloud", setup.ProviderSpec{Credential: credential})
	m, err := w.svc.CreateModel(context.Background(), w.acme, p.ID, "big-1", "", 0)
	if err != nil || m.Test != setup.Testing || m.Usable() || len(w.queued) != 1 || w.queued[0] != w.acmeID+"/"+m.ID {
		t.Fatalf("a new model is tested at once: %+v, %q, %v", m, w.queued, err)
	}
	_, err = w.targets(w.acmeID, prompts.Page)
	if wantCode(t, err, plxerr.AIModelNotConfigured); !strings.Contains(err.Error(), "test") {
		t.Errorf("the reason is the missing test: %v", err)
	}
	if err := w.svc.RunTest(context.Background(), w.acmeID, m.ID, schema.AnswerSchema()); err != nil {
		t.Fatal(err)
	}
	m = w.find(w.acme, m.ID)
	if m.Test != setup.Passed || m.Profile.Format != provider.FormatStrict || !m.Profile.Images || !m.Profile.Reports || m.ContextTokens != 0 {
		t.Errorf("what was measured is stored, and nothing is guessed: %+v", m)
	}
	// The first model does every task.
	for _, task := range prompts.Tasks() {
		if got, err := w.targets(w.acmeID, task); err != nil || !slices.Equal(got, []string{"big-1"}) {
			t.Errorf("%s: %q, %v", task, got, err)
		}
	}
	// Another organisation gets nothing of it.
	w.allow(w.globex, setup.PolicyAny)
	_, err = w.targets(w.globexID, prompts.Page)
	wantCode(t, err, plxerr.AIModelNotConfigured)
	if providers, choices, err := w.svc.List(context.Background(), w.globex); err != nil || len(providers) != 0 || len(choices) != 0 {
		t.Errorf("another organisation sees %v, %v, %v", providers, choices, err)
	}
	wantCode(t, w.svc.DeleteProvider(context.Background(), w.globex, p.ID), plxerr.ResourceNotFound)
	_, err = w.svc.SetChoice(context.Background(), w.globex, prompts.Page, m.ID, "")
	wantCode(t, err, plxerr.ResourceNotFound)
}

// Verifies: AI-001.
func TestAnInstallationThatPermitsNoAI_AI_001(t *testing.T) {
	w := newWorld(t, func(o *setup.Options) { o.Enabled = false })
	_, err := w.svc.CreateProvider(context.Background(), w.acme, "cloud", setup.ProviderSpec{Name: "x", BaseURL: "https://api.example/v1"})
	wantCode(t, err, plxerr.AINotAllowed)
	_, err = w.targets(w.acmeID, prompts.Page)
	wantCode(t, err, plxerr.AINotAllowed)
	if policy, enabled, err := w.svc.GetPolicy(context.Background(), w.acmeID); err != nil || enabled || policy != setup.PolicyOff {
		t.Errorf("got %s, %v, %v", policy, enabled, err)
	}
}

// Verifies: AI-001, AI-040.
// An installation offers its providers; an organisation's own choice wins.
func TestChoicesOfTheOrganisationWin_AI_001(t *testing.T) {
	w := newWorld(t, nil)
	ctx := context.Background()
	hosted := w.provider(w.installation, "hosted", setup.ProviderSpec{Credential: credential, OfferedToAll: true})
	local := w.provider(w.installation, "ollama", setup.ProviderSpec{BaseURL: "http://ollama:11434/v1", OfferedTo: []string{w.acmeID}})
	if !local.Local || hosted.Local || !slices.Equal(local.OfferedTo, []string{w.acmeID}) {
		t.Fatalf("local %+v, hosted %+v", local, hosted)
	}
	hostedModel := w.model("", w.installation, hosted.ID, "hosted-1")
	localModel := w.model("", w.installation, local.ID, "local-1")
	own := w.provider(w.acme, "own", setup.ProviderSpec{Credential: credential})
	w.allow(w.acme, setup.PolicyAny)
	w.allow(w.globex, setup.PolicyAny)

	// The installation's first model does everything for both.
	for _, org := range []string{w.acmeID, w.globexID} {
		if got, err := w.targets(org, prompts.Edit); err != nil || !slices.Equal(got, []string{"hosted-1"}) {
			t.Fatalf("got %q, %v", got, err)
		}
	}
	// What the organisation chooses for everything wins over what the
	// installation chooses for one task.
	ownModel := w.model(w.acmeID, w.acme, own.ID, "own-1")
	if _, err := w.svc.SetChoice(ctx, w.installation, prompts.Edit, localModel.ID, hostedModel.ID); err != nil {
		t.Fatal(err)
	}
	for task, want := range map[prompts.Task][]string{prompts.Edit: {"own-1"}, prompts.Page: {"own-1"}} {
		if got, err := w.targets(w.acmeID, task); err != nil || !slices.Equal(got, want) {
			t.Errorf("%s: %q, %v; want %q", task, got, err, want)
		}
	}
	// Globex is not offered the local model: the one that takes over does it.
	if got, err := w.targets(w.globexID, prompts.Edit); err != nil || !slices.Equal(got, []string{"hosted-1"}) {
		t.Errorf("got %q, %v", got, err)
	}
	// It chooses for one task, with one that takes over.
	choices, err := w.svc.SetChoice(ctx, w.acme, prompts.Edit, localModel.ID, ownModel.ID)
	if err != nil || len(choices) != 4 {
		t.Fatalf("got %+v, %v", choices, err)
	}
	if got, err := w.targets(w.acmeID, prompts.Edit); err != nil || !slices.Equal(got, []string{"local-1", "own-1"}) {
		t.Errorf("got %q, %v", got, err)
	}
	// Only local models: the choice for everything is not one, and it is not
	// passed over in silence.
	w.allow(w.acme, setup.PolicyLocal)
	if got, err := w.targets(w.acmeID, prompts.Edit); err != nil || !slices.Equal(got, []string{"local-1"}) {
		t.Errorf("got %q, %v", got, err)
	}
	_, err = w.targets(w.acmeID, prompts.Page)
	wantCode(t, err, plxerr.AINotAllowed)

	// An organisation sees what it is offered, not to whom else.
	providers, _, err := w.svc.List(ctx, w.acme)
	if err != nil || len(providers) != 3 {
		t.Fatalf("got %+v, %v", providers, err)
	}
	for _, p := range providers {
		if p.Installation && (p.CredentialHint != "" || p.OfferedToAll || len(p.OfferedTo) > 0 || len(p.Models) != 1) {
			t.Errorf("an organisation learns %+v", p)
		}
	}
	// It cannot change what belongs to the installation, and the installation
	// chooses only its own models.
	_, err = w.svc.UpdateModel(ctx, w.acme, hostedModel.ID, "mine", 1)
	wantCode(t, err, plxerr.ResourceNotFound)
	_, err = w.svc.SetChoice(ctx, w.installation, prompts.Page, ownModel.ID, "")
	wantCode(t, err, plxerr.ResourceNotFound)
	if providers, choices, err := w.svc.List(ctx, w.installation); err != nil || len(providers) != 2 || len(choices) != 2 {
		t.Errorf("the installation sees only its own: %+v, %+v, %v", providers, choices, err)
	}
	// A choice is taken back by naming no model.
	if _, err := w.svc.SetChoice(ctx, w.acme, prompts.Edit, "", ""); err != nil {
		t.Fatal(err)
	}
	w.allow(w.acme, setup.PolicyAny)
	if got, err := w.targets(w.acmeID, prompts.Edit); err != nil || !slices.Equal(got, []string{"own-1"}) {
		t.Errorf("got %q, %v", got, err)
	}
	// A provider that is switched off does nothing, and it is said.
	spec := setup.ProviderSpec{Name: "Own", BaseURL: own.BaseURL}
	if _, err := w.svc.UpdateProvider(ctx, w.acme, own.ID, spec); err != nil {
		t.Fatal(err)
	}
	_, err = w.targets(w.acmeID, prompts.Page)
	if wantCode(t, err, plxerr.AIModelNotConfigured); !strings.Contains(err.Error(), "switched off") {
		t.Errorf("got %v", err)
	}
}

// Verifies: SEC-106, AI-001.
func TestACredentialIsSealedAndBelongsToItsHost_SEC_106(t *testing.T) {
	w := newWorld(t, nil)
	ctx := context.Background()
	var sent []string
	w.answer = func(r *http.Request, prompt string) (int, string) {
		sent = append(sent, r.URL.Host+" "+r.Header.Get("Authorization"))
		return capable(r, prompt)
	}
	p := w.provider(w.acme, "cloud", setup.ProviderSpec{Credential: credential, BaseURL: "https://API.example/v1/chat/completions/"})
	if p.BaseURL != "https://api.example/v1" || p.CredentialHint == "" || strings.Contains(p.CredentialHint, credential[:8]) {
		t.Errorf("got %+v", p)
	}
	m := w.model(w.acmeID, w.acme, p.ID, "big-1")
	if len(sent) == 0 || sent[0] != "api.example Bearer "+credential || w.hosts[0] != "api.example" {
		t.Errorf("sent %q to %q", sent, w.hosts)
	}
	var stored, audited string
	err := w.db.InTx(ctx, storage.Tenant{OrganizationID: w.acmeID}, func(ctx context.Context, tx pgx.Tx) error {
		if err := tx.QueryRow(ctx, `SELECT encode(secret, 'escape') FROM ai_providers`).Scan(&stored); err != nil {
			return err //nolint:wrapcheck // a test
		}
		return tx.QueryRow(ctx, `SELECT string_agg(detail, ' ') FROM audit_log`).Scan(&audited) //nolint:wrapcheck // a test
	})
	if err != nil || strings.Contains(stored, credential) || strings.Contains(audited, credential) || !strings.Contains(audited, "origin=https://api.example") {
		t.Errorf("stored %q, audited %q, %v", stored, audited, err)
	}

	// Another host does not get it.
	spec := setup.ProviderSpec{Name: "Cloud", BaseURL: "https://evil.example/v1", Enabled: true}
	_, err = w.svc.UpdateProvider(ctx, w.acme, p.ID, spec)
	wantCode(t, err, plxerr.PreconditionFailed)
	// The same host does, and the model keeps its test unless the address
	// or the credential changed.
	spec.BaseURL = p.BaseURL
	if _, err := w.svc.UpdateProvider(ctx, w.acme, p.ID, spec); err != nil {
		t.Fatal(err)
	}
	if !w.find(w.acme, m.ID).Usable() {
		t.Error("a new name does not undo a test")
	}
	spec.BaseURL, spec.Credential = "https://other.example/v1", "unit-test-credential-0002"
	if _, err := w.svc.UpdateProvider(ctx, w.acme, p.ID, spec); err != nil {
		t.Fatal(err)
	}
	if got := w.find(w.acme, m.ID); got.Usable() || got.Test != setup.Untested {
		t.Errorf("another service is not tested yet: %+v", got)
	}
	sent = nil
	if err := w.svc.RunTest(ctx, w.acmeID, m.ID, schema.AnswerSchema()); err != nil || sent[0] != "other.example Bearer unit-test-credential-0002" {
		t.Errorf("sent %q, %v", sent, err)
	}
	spec.Credential, spec.ClearCredential = "", true
	if p, err = w.svc.UpdateProvider(ctx, w.acme, p.ID, spec); err != nil || p.CredentialHint != "" {
		t.Errorf("got %+v, %v", p, err)
	}
	sent = nil
	if err := w.svc.RunTest(ctx, w.acmeID, m.ID, schema.AnswerSchema()); err != nil || sent[0] != "other.example " {
		t.Errorf("sent %q, %v", sent, err)
	}
}

// Verifies: AI-001, DX-003.
func TestATestSaysWhatIsWrong_AI_001(t *testing.T) {
	w := newWorld(t, nil)
	ctx := context.Background()
	p := w.provider(w.acme, "cloud", setup.ProviderSpec{Credential: credential})
	m := w.model(w.acmeID, w.acme, p.ID, "big-1")
	for _, tc := range []struct {
		status int
		text   string
		want   plxerr.Code
	}{
		{http.StatusUnauthorized, "", plxerr.AICredentialRefused},
		{http.StatusOK, "I would rather not.", plxerr.AIModelAbilityMissing},
	} {
		w.answer = func(*http.Request, string) (int, string) { return tc.status, tc.text }
		if got, err := w.svc.TestModel(ctx, w.acme, m.ID); err != nil || got.Test != setup.Testing {
			t.Fatalf("got %+v, %v", got, err)
		}
		if err := w.svc.RunTest(ctx, w.acmeID, m.ID, schema.AnswerSchema()); err != nil {
			t.Fatal(err)
		}
		if got := w.find(w.acme, m.ID); got.Test != setup.Failed || got.TestCode != tc.want.String() || got.TestMessage == "" || got.Usable() {
			t.Errorf("got %+v, want %s", got, tc.want)
		}
	}
	if m, err := w.svc.UpdateModel(ctx, w.acme, m.ID, "Big", 128000); err != nil || m.Name != "Big" || m.ContextTokens != 128000 {
		t.Errorf("got %+v, %v", m, err)
	}
	if err := w.svc.DeleteModel(ctx, w.acme, m.ID); err != nil {
		t.Fatal(err)
	}
	if err := w.svc.RunTest(ctx, w.acmeID, m.ID, schema.AnswerSchema()); err != nil {
		t.Errorf("the test of a deleted model is over: %v", err)
	}
	if err := w.svc.DeleteProvider(ctx, w.acme, p.ID); err != nil {
		t.Fatal(err)
	}
	if providers, choices, err := w.svc.List(ctx, w.acme); err != nil || len(providers) != 0 || len(choices) != 0 {
		t.Errorf("got %v, %v, %v", providers, choices, err)
	}
}

// Verifies: AI-001, AI-040, SEC-105.
func TestWhatIsRefusedAtSetup_AI_001(t *testing.T) {
	w := newWorld(t, nil)
	ctx := context.Background()
	good := setup.ProviderSpec{Name: "Cloud", BaseURL: "https://api.example/v1", Enabled: true}
	for name, tc := range map[string]struct {
		sc     setup.Scope
		key    string
		change func(*setup.ProviderSpec)
	}{
		"a key with capitals":               {w.acme, "Cloud", func(*setup.ProviderSpec) {}},
		"no name":                           {w.acme, "cloud", func(s *setup.ProviderSpec) { s.Name = " " }},
		"no URL":                            {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "api.example" }},
		"a URL with a credential":           {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "https://a:b@api.example/v1" }},
		"a URL with a query":                {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "https://api.example/v1?key=1" }},
		"an address":                        {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "https://10.0.0.1/v1" }},
		"no TLS":                            {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "http://api.example/v1" }},
		"a local model of an organisation":  {w.acme, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "http://ollama:11434/v1" }},
		"no TLS for a host nobody listed":   {w.installation, "cloud", func(s *setup.ProviderSpec) { s.BaseURL = "http://vllm:8000/v1" }},
		"a credential with a line break":    {w.acme, "cloud", func(s *setup.ProviderSpec) { s.Credential = "a\nb" }},
		"a credential set and removed":      {w.acme, "cloud", func(s *setup.ProviderSpec) { s.Credential, s.ClearCredential = "a", true }},
		"an organisation's offer to others": {w.acme, "cloud", func(s *setup.ProviderSpec) { s.OfferedToAll = true }},
		"an offer to nobody known":          {w.installation, "cloud", func(s *setup.ProviderSpec) { s.OfferedTo = []string{"acme"} }},
	} {
		spec := good
		tc.change(&spec)
		if _, err := w.svc.CreateProvider(ctx, tc.sc, tc.key, spec); err == nil {
			t.Errorf("%s is accepted", name)
		} else if _, ok := plxerr.CodeOf(err); !ok {
			t.Errorf("%s: %v has no code", name, err)
		}
	}
	p := w.provider(w.acme, "cloud", setup.ProviderSpec{})
	_, err := w.svc.CreateProvider(ctx, w.acme, "cloud", good)
	wantCode(t, err, plxerr.ResourceExists)
	for _, model := range []string{"", "two words", strings.Repeat("x", 201)} {
		_, err := w.svc.CreateModel(ctx, w.acme, p.ID, model, "", 0)
		wantCode(t, err, plxerr.InvalidFormat)
	}
	_, err = w.svc.CreateModel(ctx, w.acme, p.ID, "big", "", -1)
	wantCode(t, err, plxerr.InvalidFormat)
	m := w.model(w.acmeID, w.acme, p.ID, "big")
	_, err = w.svc.SetChoice(ctx, w.acme, "poem", m.ID, "")
	wantCode(t, err, plxerr.InvalidEnumValue)
	_, err = w.svc.SetChoice(ctx, w.acme, prompts.Page, m.ID, m.ID)
	wantCode(t, err, plxerr.InvalidFormat)
	wantCode(t, w.svc.SetPolicy(ctx, w.acme, "some"), plxerr.InvalidEnumValue)
	wantCode(t, w.svc.SetPolicy(ctx, w.installation, setup.PolicyAny), plxerr.InvalidFormat)
}

// Verifies: LIM-001, AI-001.
func TestHowManyThereMayBe_LIM_001(t *testing.T) {
	w := newWorld(t, func(o *setup.Options) {
		o.Limits = func(context.Context, pgx.Tx, string) (limits.Set, error) {
			set, err := limits.Defaults().Tighten(limits.AiProvidersPerOrganization, limits.ScopeOrganization, 1)
			if err != nil {
				return set, err //nolint:wrapcheck // a test
			}
			return set.Tighten(limits.AiModelsPerProvider, limits.ScopeOrganization, 1) //nolint:wrapcheck // a test
		}
	})
	p := w.provider(w.acme, "one", setup.ProviderSpec{})
	_, err := w.svc.CreateProvider(context.Background(), w.acme, "two", setup.ProviderSpec{Name: "Two", BaseURL: "https://two.example/v1"})
	wantCode(t, err, plxerr.LimitExceeded)
	w.model(w.acmeID, w.acme, p.ID, "one")
	_, err = w.svc.CreateModel(context.Background(), w.acme, p.ID, "two", "", 0)
	wantCode(t, err, plxerr.LimitExceeded)
}

// Verifies: AI-040, SEC-100, SEC-103.
func TestWhoMaySetUp_AI_040(t *testing.T) {
	_, err := setup.Organization(auth.Principal{OrganizationID: "acme", Identity: auth.Identity{Kind: auth.KindUser, SecondFactor: true}, Permissions: []auth.Permission{auth.AIUse}})
	wantCode(t, err, plxerr.PermissionDenied)
	_, err = setup.Organization(auth.Principal{OrganizationID: "acme", Identity: auth.Identity{Kind: auth.KindUser}, Permissions: []auth.Permission{auth.AIManage}})
	wantCode(t, err, plxerr.MultiFactorRequired)
	_, err = setup.Installation(auth.Identity{Kind: auth.KindUser, SecondFactor: true})
	wantCode(t, err, plxerr.PermissionDenied)
	_, err = setup.Installation(auth.Identity{Kind: auth.KindUser, InstallationAdmin: true})
	wantCode(t, err, plxerr.MultiFactorRequired)
	_, err = setup.Installation(auth.Identity{Kind: auth.KindUser, InstallationAdmin: true, SecondFactor: true})
	wantCode(t, err, plxerr.StepUpRequired)
	_, err = setup.Installation(auth.Identity{Kind: auth.KindUser, InstallationAdmin: true, SecondFactor: true}.WithStepUp(time.Hour))
	wantCode(t, err, plxerr.StepUpExpired)
	_, err = setup.Installation(auth.Identity{Kind: auth.KindToken, InstallationAdmin: true, SecondFactor: true})
	wantCode(t, err, plxerr.PermissionDenied)
}
