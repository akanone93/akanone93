// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
)

// Verifies: USSD-031, USSD-032.
// The request a process logs enrols it: with the identifier it was given, the
// role in the same process as the api role is accepted without a connection
// between them. Before that it is refused, and says so once.
func TestUSSDRuntimeEnrols_USSD_031(t *testing.T) {
	t.Parallel()
	w := governancetest.New(t)
	w.Now = time.Now()
	certFile, keyFile, _ := testIdentity(t)
	dir := t.TempDir()
	start := func(id string) (*Server, *logged) {
		t.Helper()
		cfg := testConfig(t, "server:\n  roles: [api, worker, ussd]\n  listen: \"127.0.0.1:0\"\n  publicBaseURL: \"https://plux.example\"\n"+
			"  internalTLS: {caFile: "+certFile+", certFile: "+certFile+", keyFile: "+keyFile+"}\n"+
			"database:\n  url: \""+w.DB.Pool().Config().ConnString()+"\"\n"+
			"objectStorage:\n  directory: \""+filepath.Join(dir, "objects")+"\"\n"+
			"signing:\n  directory: \""+filepath.Join(dir, "keys")+"\"\n"+
			"ussd:\n  listen: \""+freeAddr(t)+"\"\n  runtimeID: \""+id+"\"\n")
		log := &logged{}
		built, err := Build(t.Context(), cfg, log.logger(), "test")
		if err != nil {
			t.Fatalf("Build: %v", err)
		}
		ctx, cancel := context.WithCancel(context.Background())
		done := make(chan error, 1)
		go func() { done <- built.Server.Run(ctx) }()
		t.Cleanup(func() {
			cancel()
			if err := <-done; err != nil {
				t.Errorf("Run: %v", err)
			}
			built.Close()
		})
		return built.Server, log
	}
	until := func(what string, f func() bool) {
		t.Helper()
		for deadline := time.Now().Add(30 * time.Second); !f(); time.Sleep(20 * time.Millisecond) {
			if time.Now().After(deadline) {
				t.Fatalf("never: %s", what)
			}
		}
	}
	accepted := func(s *Server) bool {
		i := slices.IndexFunc(s.components, func(c Component) bool { return c.Name() == "ussd-runtime" })
		watch, ok := s.components[i].(*runtimeWatch)
		return ok && watch.Ready(context.Background()) == nil
	}

	s, log := start(w.NewID(t))
	until("the refused runtime writes its request", func() bool { return log.enrolment() != "" })
	if accepted(s) {
		t.Error("a runtime nobody enrolled is accepted")
	}
	configs, err := seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log})
	if err != nil {
		t.Fatal(err)
	}
	replay := dpop.NewReplay(cache.NewMemory(w.Clock), dpop.FailClosed, 1000, w.Clock, nil)
	admin, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: limits.Defaults(), Crypter: w.Signer, Settings: configs, Replay: replay})
	if err != nil {
		t.Fatal(err)
	}
	enrolled, err := admin.Enrol(t.Context(), w.Owner, runtimes.EnrolParams{Request: log.enrolment(), Name: "one", Scopes: []runtimes.Scope{{OrganizationID: w.Org, AppID: w.App}}})
	if err != nil {
		t.Fatal(err)
	}
	s, log = start(enrolled.ID)
	until("the enrolled runtime is accepted", func() bool { return accepted(s) })
	if log.enrolment() != "" {
		t.Error("an enrolled runtime asks to be enrolled")
	}
}

// Verifies: USSD-032.
// The key that names sessions is the same for every instance with the runtime's
// keys, and another for every other runtime.
func TestUSSDIndexKey_USSD_032(t *testing.T) {
	t.Parallel()
	key := func(dir string) []byte {
		t.Helper()
		cfg := testConfig(t, base+"signing:\n  directory: \""+dir+"\"\n")
		keys, err := buildRuntimeKeys(cfg)
		if err != nil {
			t.Fatal(err)
		}
		out, err := (&serverRuntime{keys: keys}).indexKey(t.Context())
		if err != nil || len(out) != 32 {
			t.Fatalf("%d bytes, %v", len(out), err)
		}
		return out
	}
	one := t.TempDir()
	first := key(one)
	if !bytes.Equal(first, key(one)) || bytes.Equal(first, key(t.TempDir())) {
		t.Error("the key does not follow the runtime's keys")
	}
	if _, err := buildRuntimeKeys(&config.Config{Signing: config.Signing{Backend: "kms"}}); err == nil {
		t.Error("a backend without the keys of a runtime is accepted")
	}
}

// Verifies: BND-008, CHN-010.
// The role accepts what the compiler of the same build can require.
func TestUSSDRuntimeFeatures_BND_008(t *testing.T) {
	t.Parallel()
	all := runtimeFeatures()
	for _, want := range []string{"pxl.v1", "messaging.sms.v1", "widget.Text.v1", "type.EdgeInsets.v1"} {
		if !slices.Contains(all, want) {
			t.Errorf("the role lacks %s", want)
		}
	}
	if slices.ContainsFunc(all, func(f string) bool { return !strings.Contains(f, ".v") }) {
		t.Error("a feature without its revision")
	}
}
