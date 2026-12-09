// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"encoding/json"
	"fmt"
	"sync"
	"testing"
	"testing/fstest"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// deviceCatalogue knows one device-placed function.
type deviceCatalogue struct{}

func (deviceCatalogue) Function(name, _ string) (compiler.FunctionInfo, bool) {
	if name != "loans.calc" {
		return compiler.FunctionInfo{}, false
	}
	return compiler.FunctionInfo{Placement: schema.PlacementDevice, Version: 1}, true
}

func (deviceCatalogue) DeviceFunctionsEnabled() bool { return true }

// ctxModules links like the function service: with the context of the
// request that made it, which fails once that request is over.
type ctxModules struct {
	ctx  context.Context //nolint:containedctx // the fake mirrors the service's captured request context
	mu   *sync.Mutex
	used *int
}

func (m ctxModules) Module(string, []compiler.DeviceFunctionRef) (compiler.DeviceModule, error) {
	if err := m.ctx.Err(); err != nil {
		return compiler.DeviceModule{}, fmt.Errorf("begin: %w", err)
	}
	m.mu.Lock()
	*m.used++
	m.mu.Unlock()
	return compiler.DeviceModule{Wasm: []byte("\x00asm\x01\x00\x00\x00"), ABIVersion: 1, Index: map[string]uint32{"loans.calc": 0}}, nil
}

// devicePlugin serves the conformance project with the loans plugin granted
// a device-placed function.
type devicePlugin struct{ drafts }

func (d devicePlugin) DraftFiles(ctx context.Context, tx pgx.Tx, env string) (fstest.MapFS, error) {
	m, err := d.drafts.DraftFiles(ctx, tx, env)
	if err != nil {
		return nil, err
	}
	var doc map[string]any
	if err := json.Unmarshal(m[pluginFile].Data, &doc); err != nil {
		d.t.Fatal(err)
	}
	doc["capabilities"].(map[string]any)["functions"] = []any{map[string]any{"id": "01c0c450-6c00-7000-8000-0000000fff01", "function": "loans.calc"}}
	data, err := json.Marshal(doc)
	if err != nil {
		d.t.Fatal(err)
	}
	m[pluginFile] = &fstest.MapFile{Data: data}
	return m, nil
}

const pluginFile = "plugins/loans/plugin.json"

// Verifies: DEV-010, CMP-002.
// Each push links its device module with its own request's context: the
// session keeps its compile cache, but the module source of the first push,
// whose request has ended, is not used by the later ones.
func TestPushPatch_LinksDeviceModulesWithThePushContext_DEV_010(t *testing.T) {
	f := newPushFixture(t, 0)
	var mu sync.Mutex
	used := 0
	o := f.opts
	o.Drafts = devicePlugin{drafts{t}}
	o.CompileOptions = func(ctx context.Context, _ pgx.Tx, _, _, _ string) (compiler.Options, error) {
		co := compiler.DefaultOptions()
		co.IconFont = func(set icons.Set, names []string) ([]byte, error) {
			return fmt.Appendf(nil, "font %s %v", set, names), nil
		}
		co.Functions = deviceCatalogue{}
		co.DeviceModules = ctxModules{ctx: ctx, mu: &mu, used: &used}
		return co, nil
	}
	svc, err := devsession.New(o)
	if err != nil {
		t.Fatal(err)
	}
	f.svc = svc
	s, _ := f.open(t)

	first, cancel := context.WithCancel(context.Background())
	if _, err := svc.PushPatch(first, f.Developer, s.ID, []devsession.DocumentPatch{replace("/state/1/default", json.Number("24"))}); err != nil {
		t.Fatalf("first push: %v", err)
	}
	cancel()

	second, err := svc.PushPatch(context.Background(), f.Developer, s.ID, []devsession.DocumentPatch{replace("/state/1/default", json.Number("36"))})
	if err != nil {
		t.Fatalf("second push: %v\n%v", err, second.Diagnostics)
	}
	mu.Lock()
	defer mu.Unlock()
	if used != 2 {
		t.Errorf("modules linked %d times, want once per push", used)
	}
}
