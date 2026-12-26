// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bufio"
	"context"
	"crypto/tls"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/jobs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
)

// localModel is a model server as an installation runs one: it answers the
// questions of the test and then the request.
func localModel(t *testing.T) *httptest.Server {
	t.Helper()
	const page = `{"kind":"final","summary":"Added a page.","operations":[{"op":"createDocument","plugin":"welcome","document":{"kind":"page","key":"counter","route":"counter","pageKind":"screen","title":"Counter","root":{"type":"Column","children":[{"id":"@hello","type":"Text","props":{"data":"Hello"}}]}}}]}`
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		answer := "yes"
		switch text := string(body); {
		case r.URL.Path != "/v1/chat/completions":
			http.NotFound(w, r)
			return
		case strings.Contains(text, "Add a counter page."):
			answer = page
		case strings.Contains(text, "image_url"):
			answer = "Red"
		case strings.Contains(text, "kind"):
			answer = `{"kind":"need","items":["Text"]}`
		}
		content, _ := json.Marshal(answer)
		w.Header().Set("Content-Type", "text/event-stream")
		_, _ = fmt.Fprintf(w, "data: {\"choices\":[{\"delta\":{\"content\":%s},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":500,\"completion_tokens\":70}}\n\ndata: [DONE]\n\n", content)
	}))
	t.Cleanup(srv.Close)
	return srv
}

// egressStandIn takes the place of the egress role, which never connects to
// loopback: it accepts tunnels from a client with the internal identity to
// one host and leads them to addr.
func egressStandIn(t *testing.T, certFile, keyFile, host, addr string) (listen string, tunnels *atomic.Int32) {
	t.Helper()
	cert, err := tls.LoadX509KeyPair(certFile, keyFile)
	if err != nil {
		t.Fatal(err)
	}
	l, err := tls.Listen("tcp", "127.0.0.1:0", &tls.Config{Certificates: []tls.Certificate{cert}, ClientAuth: tls.RequireAnyClientCert, MinVersion: tls.VersionTLS13})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = l.Close() })
	tunnels = new(atomic.Int32)
	tunnel := func(conn net.Conn) {
		defer func() { _ = conn.Close() }()
		br := bufio.NewReader(conn)
		req, err := http.ReadRequest(br)
		if err != nil || req.Method != http.MethodConnect || req.Host != host {
			_, _ = io.WriteString(conn, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
			return
		}
		up, err := (&net.Dialer{}).DialContext(context.Background(), "tcp", addr)
		if err != nil {
			return
		}
		defer func() { _ = up.Close() }()
		tunnels.Add(1)
		_, _ = io.WriteString(conn, "HTTP/1.1 200 OK\r\n\r\n")
		go func() { _, _ = io.Copy(up, br); _ = up.Close() }()
		_, _ = io.Copy(conn, up)
	}
	go func() {
		for {
			conn, err := l.Accept()
			if err != nil {
				return
			}
			go tunnel(conn)
		}
	}()
	return l.Addr().String(), tunnels
}

// Verifies: AI-001, AI-002, AI-005, AI-006, SRV-001, SRV-024.
// A process with the ai role takes the test of a new model and a person's
// request from the queue, reaches the model through the egress role only, and
// leaves the proposal for the person.
func TestTheAIRoleRunsRequests_AI_001(t *testing.T) {
	t.Parallel()
	url, dir := storagetest.SchemaURL(t), t.TempDir()
	certFile, keyFile, _ := testIdentity(t)
	model := localModel(t)
	egressAddr, tunnels := egressStandIn(t, certFile, keyFile, "ollama:11434", model.Listener.Addr().String())
	addr := freeAddr(t)
	cfg := testConfig(t, "server:\n  roles: [api, worker, ai]\n  listen: \""+addr+"\"\n  publicBaseURL: \"http://"+addr+"\"\n  shutdownGrace: 10s\n"+
		"database:\n  url: \""+url+"\"\n"+
		"objectStorage:\n  directory: \""+filepath.Join(dir, "objects")+"\"\n"+
		"signing:\n  directory: \""+filepath.Join(dir, "keys")+"\"\n"+
		"ai:\n  enabled: true\n  egressAddr: \""+egressAddr+"\"\n"+
		"  internalTLS:\n    caFile: "+certFile+"\n    certFile: "+certFile+"\n    keyFile: "+keyFile+"\n"+
		"egress:\n  ai:\n    clientName: plux-ai\n    privateHosts: [\"ollama:11434\"]\n")
	ctx, cancel := context.WithCancel(context.Background())
	built, err := Build(ctx, cfg, discard(), "test")
	if err != nil {
		cancel()
		t.Fatalf("Build: %v", err)
	}
	done := make(chan error, 1)
	go func() { done <- built.Server.Run(ctx) }()
	t.Cleanup(func() {
		cancel()
		if err := <-done; err != nil {
			t.Errorf("Run: %v", err)
		}
		built.Close()
	})
	waitReady(t, "http://"+addr)

	svc, owner, app := aiPeople(ctx, t, cfg, url)
	admin, err := setup.Organization(owner)
	if err != nil {
		t.Fatal(err)
	}
	if err := svc.AI.Setup.SetPolicy(ctx, admin, setup.PolicyLocal); err != nil {
		t.Fatal(err)
	}
	installation, err := setup.Installation(owner.Identity)
	if err != nil {
		t.Fatal(err)
	}
	provider, err := svc.AI.Setup.CreateProvider(ctx, installation, "ollama", setup.ProviderSpec{Name: "Ollama", BaseURL: "http://ollama:11434/v1", Enabled: true, OfferedToAll: true})
	if err != nil || !provider.Local {
		t.Fatalf("the local provider: %+v, %v", provider, err)
	}
	if _, err := svc.AI.Setup.CreateModel(ctx, installation, provider.ID, "llama", "", 128_000); err != nil {
		t.Fatal(err)
	}
	until(t, "the model is tested", func() bool {
		providers, _, err := svc.AI.Setup.List(ctx, installation)
		if err != nil {
			t.Fatal(err)
		}
		m := providers[0].Models[0]
		if m.Test == setup.Failed {
			t.Fatalf("the test of the model failed: %s %s", m.TestCode, m.TestMessage)
		}
		return m.Test == setup.Passed
	})

	plugins, err := svc.Documents.ListPlugins(ctx, owner, app, storage.Cursor{}, 1)
	if err != nil {
		t.Fatal(err)
	}
	asked, err := svc.AI.Proposals.Start(ctx, owner, proposal.Ask{AppID: app, PluginID: plugins[0].ID, Task: prompts.Page, Prompt: "Add a counter page."})
	if err != nil {
		t.Fatal(err)
	}
	var got proposal.Proposal
	until(t, "the request has ended", func() bool {
		if got, err = svc.AI.Proposals.Get(ctx, owner, asked.ID); err != nil {
			t.Fatal(err)
		}
		return !got.Status.Active()
	})
	if got.Status != proposal.Ready || len(got.Changes) != 1 || !got.Local || got.Model != "llama" {
		t.Errorf("the proposal: %+v", got)
	}
	if tunnels.Load() == 0 {
		t.Error("the model was reached without the egress role")
	}
	resp, err := get(t, http.DefaultClient, "http://"+addr+"/metrics")
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = resp.Body.Close() }()
	if body, _ := io.ReadAll(resp.Body); !strings.Contains(string(body), `plux_ai_requests_total{result="ready",task="page"} 1`) {
		t.Error("the metrics do not count the request")
	}
}

// aiPeople makes an organisation with the starter app beside a running
// server, and services that queue jobs for it.
func aiPeople(ctx context.Context, t *testing.T, cfg *config.Config, url string) (svc *Services, owner auth.Principal, appID string) {
	t.Helper()
	fatal := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}
	db, err := storage.Open(ctx, storage.Options{URL: url})
	fatal(err)
	t.Cleanup(db.Close)
	backend, err := BuildSigning(cfg)
	fatal(err)
	client, err := jobs.New(jobs.Options{Pool: db.Pool(), Log: discard()})
	fatal(err)
	svc, err = BuildServices(ctx, cfg, db, cache.NewMemory(nil), limits.Defaults(), backend, WorkDeps{Queue: &JobQueue{client: client}, Log: discard()})
	fatal(err)
	user, invitation, err := svc.Auth.Bootstrap(ctx, "admin@example.com")
	fatal(err)
	_, err = svc.Auth.AcceptInvitation(ctx, invitation, "Admin", "correct horse battery")
	fatal(err)
	id := auth.Identity{Kind: auth.KindUser, ID: user.ID, UserID: user.ID, Display: "Admin", SecondFactor: true, InstallationAdmin: true}.WithStepUp(0)
	org, err := svc.Tenancy.CreateOrganization(ctx, id, "acme", "Acme")
	fatal(err)
	owner, err = svc.Auth.Resolve(ctx, id, org.ID)
	fatal(err)
	app, err := svc.Tenancy.CreateApp(ctx, owner, "demo", "Demo")
	fatal(err)
	var files []document.File
	for path, content := range aitest.Sample(t, "starter") {
		if !strings.HasPrefix(path, "assets/") {
			files = append(files, document.File{Path: path, Content: content})
		}
	}
	_, err = svc.Documents.Import(ctx, owner, app.ID, "", "import", files)
	fatal(err)
	return svc, owner, app.ID
}

// until waits for something the running server does.
func until(t *testing.T, what string, done func() bool) {
	t.Helper()
	for deadline := time.Now().Add(30 * time.Second); !done(); time.Sleep(50 * time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("waited in vain: %s", what)
		}
	}
}
