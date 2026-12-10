// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"encoding/json"
	"fmt"
	"slices"
	"strings"
	"sync/atomic"
	"testing"
	"testing/fstest"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// grantedFunction is the function grantingDrafts' plugin grants, at the alias stable.
const grantedFunction = "loans.rate"

// grantingDrafts is the fixture's draft with its plugin granting grantedFunction.
type grantingDrafts struct{ drafts }

func (d grantingDrafts) DraftFiles(ctx context.Context, tx pgx.Tx, app string) (fstest.MapFS, error) {
	m, err := d.drafts.DraftFiles(ctx, tx, app)
	if err != nil {
		return nil, err
	}
	const plugin = "plugins/loans/plugin.json"
	var doc map[string]any
	if err := json.Unmarshal(m[plugin].Data, &doc); err != nil {
		return nil, fmt.Errorf("the fixture's plugin: %w", err)
	}
	caps, ok := doc["capabilities"].(map[string]any)
	if !ok {
		return nil, fmt.Errorf("the fixture's plugin has no capabilities")
	}
	caps["functions"] = []any{map[string]any{"alias": "stable", "function": grantedFunction, "id": "01b0c450-6c00-7000-8000-0000000000aa"}}
	data, err := json.Marshal(doc)
	m[plugin] = &fstest.MapFile{Data: data}
	return m, err //nolint:wrapcheck // a test
}

// Verifies: DEV-010, FN-004.
// A Studio session compiles its draft with the app's function catalogue as it
// is at the push, not as it was when the session first compiled: a draft
// refused for a function that is not deployed yet reaches the next device
// that connects once the function is deployed (build log row 358).
func TestWelcome_DraftSeesFunctionsDeployedLater_DEV_010_FN_004(t *testing.T) {
	var catalogue atomic.Pointer[compiler.FunctionSet]
	catalogue.Store(compiler.NewFunctionSet(nil, true))
	signer := &lateSigner{}
	r := newRelayWith(t, nil, func(o *devsession.Options) {
		o.Shared, o.Drafts, o.Signer = sharedLayer(t), grantingDrafts{drafts{t}}, signer
		o.CompileOptions = func(context.Context, pgx.Tx, string, string, string) (compiler.Options, error) {
			co := compiler.DefaultOptions()
			co.IconFont = func(set icons.Set, names []string) ([]byte, error) { return []byte(string(set)), nil }
			co.Functions = catalogue.Load()
			return co, nil
		}
	})
	signer.f = r.fixture
	t.Cleanup(r.svc.Close)
	ctx := context.Background()
	s, _, err := r.svc.CreateSessionOfKind(ctx, r.Developer, r.App, r.Envs["development"], devsession.KindStudio)
	if err != nil {
		t.Fatal(err)
	}
	first := r.pairDevice(t, s.ID, "device-1")
	r.connect(t, first.Ticket, first.key, &pluxv1.DevDeviceHello{})
	errs, err := consoleErrors(ctx, r, s.ID, grantedFunction)
	if err != nil {
		t.Fatal(err)
	}
	if !slices.ContainsFunc(errs, func(e *pluxv1.ErrorEvent) bool {
		return strings.Contains(e.GetError().GetMessage(), grantedFunction)
	}) {
		t.Fatalf("the console's errors %v do not name the function that is not deployed", errs)
	}

	// The function is deployed: the catalogue the next push reads has it.
	catalogue.Store(compiler.NewFunctionSet([]compiler.FunctionEntry{{
		Name: grantedFunction, Alias: "stable",
		Info: compiler.FunctionInfo{Placement: schema.PlacementServer, Version: 1},
	}}, true))
	second := r.pairDevice(t, s.ID, "device-2")
	k := r.connect(t, second.Ticket, second.key, &pluxv1.DevDeviceHello{})
	k.c.SetReadLimit(1 << 24) // a first bundle carries every section
	if b := firstBundle(t, k); b == nil {
		t.Fatal("a device that connected after the function was deployed was sent no draft")
	}
	if n := len(r.Audit(t, "devsession.patched")); n != 1 {
		t.Errorf("%d pushes were audited, want the one after the function was deployed", n)
	}

	// A new version moves the alias: a device that connects afresh is sent a
	// draft compiled with it, not the bundle signed with the old one again.
	catalogue.Store(compiler.NewFunctionSet([]compiler.FunctionEntry{{
		Name: grantedFunction, Alias: "stable",
		Info: compiler.FunctionInfo{Placement: schema.PlacementServer, Version: 2},
	}}, true))
	third := r.pairDevice(t, s.ID, "device-3")
	k = r.connect(t, third.Ticket, third.key, &pluxv1.DevDeviceHello{})
	k.c.SetReadLimit(1 << 24)
	if b := firstBundle(t, k); b == nil {
		t.Fatal("a device that connected after the alias moved was sent no draft")
	}
	if n := len(r.Audit(t, "devsession.patched")); n != 2 {
		t.Errorf("%d pushes were audited, want a second one compiled with the function's new version", n)
	}
}
