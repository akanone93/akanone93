// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// iconDrafts is the fixture's draft with an icon on the calculator page, so
// that its compilation makes an icon font.
type iconDrafts struct{ drafts }

func (d iconDrafts) DraftFiles(ctx context.Context, tx pgx.Tx, app string) (fstest.MapFS, error) {
	m, err := d.drafts.DraftFiles(ctx, tx, app)
	if err != nil {
		return nil, err
	}
	var page map[string]any
	if err := json.Unmarshal(m[calculator].Data, &page); err != nil {
		return nil, fmt.Errorf("the fixture's page: %w", err)
	}
	child, ok := dig(page, "root", "slots", "body", "slots", "child").(map[string]any)
	if !ok {
		return nil, errors.New("the fixture's page has no body child")
	}
	children, _ := child["children"].([]any)
	child["children"] = append(children, map[string]any{
		"id": "01a0c450-6c00-7000-8000-0000000000ab", "type": "Icon",
		"props": map[string]any{"icon": map[string]any{"name": "notifications"}}, "semantics": map[string]any{"decorative": true},
	})
	data, err := json.Marshal(page)
	m[calculator] = &fstest.MapFile{Data: data}
	return m, err //nolint:wrapcheck // a test
}

// dig follows keys through nested objects; nil when one is missing.
func dig(v any, keys ...string) any {
	for _, k := range keys {
		m, ok := v.(map[string]any)
		if !ok {
			return nil
		}
		v = m[k]
	}
	return v
}

// fileRecorder is a FileStore that records what it stores, or refuses.
type fileRecorder struct {
	mu     sync.Mutex
	stored map[[sha256.Size]byte][]byte
	calls  int
	refuse bool
}

func (r *fileRecorder) StoreCompiledFiles(_ context.Context, files map[[sha256.Size]byte][]byte) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.calls++
	if r.refuse {
		return errors.New("the object store is unavailable")
	}
	if r.stored == nil {
		r.stored = map[[sha256.Size]byte][]byte{}
	}
	for sum, data := range files {
		r.stored[sum] = data
	}
	return nil
}

func (r *fileRecorder) snapshot() (map[[sha256.Size]byte][]byte, int) {
	r.mu.Lock()
	defer r.mu.Unlock()
	out := make(map[[sha256.Size]byte][]byte, len(r.stored))
	for k, v := range r.stored {
		out[k] = v
	}
	return out, r.calls
}

// iconFont is the font the tests' compilations make for a set and names.
func iconFont(set icons.Set, names []string) ([]byte, error) {
	return []byte("font " + string(set) + " " + strings.Join(names, ",")), nil
}

// Verifies: DEV-010, AST-001, SEC-052.
// A dev push stores the files its compilation made (the icon fonts) under
// their content address before the device receives the bundle that names
// them, so the device can fetch each by the hash its signed bundle lists;
// a session stores a file once. When they cannot be stored nothing is
// pushed, and the console says why: a device never holds a bundle naming a
// file it cannot get (ADR-0117).
func TestPush_StoresTheFilesItsCompilationMade_DEV_010_AST_001(t *testing.T) {
	for _, refuse := range []bool{false, true} {
		t.Run(fmt.Sprintf("refused=%t", refuse), func(t *testing.T) {
			files := &fileRecorder{refuse: refuse}
			signer := &lateSigner{}
			r := newRelayWith(t, nil, func(o *devsession.Options) {
				o.Shared, o.Drafts, o.Signer, o.Files = sharedLayer(t), iconDrafts{drafts{t}}, signer, files
				o.CompileOptions = func(context.Context, pgx.Tx, string, string, string) (compiler.Options, error) {
					co := compiler.DefaultOptions()
					co.IconFont = iconFont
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
			d := r.pairDevice(t, s.ID, "device-1")
			k := r.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})
			k.c.SetReadLimit(1 << 24)

			if refuse {
				errs, err := consoleErrors(ctx, r, s.ID, "")
				if err != nil {
					t.Fatal(err)
				}
				if !strings.Contains(errs[len(errs)-1].GetError().GetMessage(), "object store") {
					t.Errorf("the console's errors %v do not say the files could not be stored", errs)
				}
				time.Sleep(300 * time.Millisecond)
				if n := len(r.Audit(t, "devsession.patched")); n != 0 {
					t.Errorf("%d pushes were audited although the files were not stored", n)
				}
				return
			}
			if b := firstBundle(t, k); b == nil {
				t.Fatal("the device received no bundle")
			}
			stored, calls := files.snapshot()
			want, _ := iconFont(icons.Material, []string{"notifications"})
			if got, ok := stored[sha256.Sum256(want)]; !ok || string(got) != string(want) || len(stored) != 1 {
				t.Fatalf("stored %d files (%d calls), want the material icon font under its SHA-256 before the bundle arrived", len(stored), calls)
			}

			// A second device is sent the same draft: nothing is stored again.
			d2 := r.pairDevice(t, s.ID, "device-2")
			k2 := r.connect(t, d2.Ticket, d2.key, &pluxv1.DevDeviceHello{})
			k2.c.SetReadLimit(1 << 24)
			if b := firstBundle(t, k2); b == nil {
				t.Fatal("the second device received no bundle")
			}
			if _, again := files.snapshot(); again != calls {
				t.Errorf("the files were stored again for the same draft: %d calls, want %d", again, calls)
			}
		})
	}
}
