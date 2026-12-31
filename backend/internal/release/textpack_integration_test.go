// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"crypto/ed25519"
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// secretWords are what an app needs so that the institution's gateway can ask for
// a secret before private pages.
var secretWords = map[string]string{
	"confirm-text.secrets":  "pin, code",
	"confirm-text.ask.view": "Enter PIN to see this page",
	"confirm-text.more":     "1 Next",
}

// addWords gives the app these texts, the same in every language.
func addWords(t *testing.T, f *fixture) {
	t.Helper()
	ctx := context.Background()
	if _, _, err := f.docs.AcquireLock(ctx, f.owner, f.app, "", "edit", false); err != nil {
		t.Fatal(err)
	}
	change := func(path string, edit func(doc map[string]any)) {
		doc, err := f.docs.GetDocument(ctx, f.owner, f.app, "", path)
		if err != nil {
			t.Fatal(err)
		}
		var v map[string]any
		if err := json.Unmarshal(doc.Content, &v); err != nil {
			t.Fatal(err)
		}
		edit(v)
		content, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := f.docs.PutDocument(ctx, f.owner, f.app, "", "edit", path, content, doc.Revision); err != nil {
			t.Fatal(err)
		}
	}
	names := slices.Sorted(maps.Keys(secretWords))
	id := func(name string) string {
		return fmt.Sprintf("01f0c450-6c00-7000-8000-0000000a22d%d", slices.Index(names, name))
	}
	change("translations/keys.json", func(doc map[string]any) {
		for name := range secretWords {
			doc["keys"] = append(doc["keys"].([]any), map[string]any{"id": id(name), "key": name})
		}
	})
	app, err := f.docs.GetDocument(ctx, f.owner, f.app, "", "app.json")
	if err != nil {
		t.Fatal(err)
	}
	var languages struct {
		SupportedLocales []string `json:"supportedLocales"`
	}
	if err := json.Unmarshal(app.Content, &languages); err != nil {
		t.Fatal(err)
	}
	for _, tag := range languages.SupportedLocales {
		change("translations/"+tag+".json", func(doc map[string]any) {
			for name, text := range secretWords {
				doc["messages"].(map[string]any)[id(name)] = text
			}
		})
	}
}

// Verifies: USSD-021.
//
// The text pack of a release is that of its app bundle, is signed with the key of
// each environment the release is on, and has no signature for another. A
// rollback has the same words under the same release.
func TestTextPackIsSignedForTheEnvironment_USSD_021(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newFixture(t)
	f.putOnUSSD(t)
	addWords(t, f)
	rel := f.releaseOfDevelopment(t)
	dev, prod := f.envs["development"].ID, f.envs["production"].ID
	if _, _, err := f.rel.TextPack(ctx, f.viewer, f.app, rel.Sequence, dev); !codeIs(err, plxerr.ResourceNotFound) {
		t.Errorf("a pack before the release was signed: %v", err)
	}
	f.promote(t, "development", rel.Sequence)
	f.run(t)

	pack, raw, err := f.rel.TextPack(ctx, f.viewer, f.app, rel.Sequence, dev)
	if err != nil {
		t.Fatal(err)
	}
	p, err := confirm.ParsePack(pack, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	if p.Release != "sha256:"+rel.AppBundleSHA256 || p.Texts["confirm-text.ask.view"]["en"].Text != secretWords["confirm-text.ask.view"] ||
		!slices.Equal(p.Words["en"].Secrets, []string{"pin", "code"}) {
		t.Errorf("the pack is not of the release %s: %s", rel.AppBundleSHA256, pack)
	}
	verify := func(env string, raw []byte) {
		t.Helper()
		var sig struct {
			KeyID string `json:"keyid"`
			Alg   string `json:"alg"`
			Sig   []byte `json:"sig"`
		}
		if err := json.Unmarshal(raw, &sig); err != nil {
			t.Fatal(err)
		}
		key, id := f.environmentKey(t, env)
		if sig.KeyID != id || sig.Alg != "ed25519" || !ed25519.Verify(key, confirm.SignedPack(pack), sig.Sig) {
			t.Errorf("the signature for %s does not hold: %s", env, raw)
		}
	}
	verify("development", raw)

	if _, _, err := f.rel.TextPack(ctx, f.viewer, f.app, rel.Sequence, prod); !codeIs(err, plxerr.ResourceNotFound) {
		t.Errorf("a pack for an environment the release never reached: %v", err)
	}
	if _, _, err := f.rel.TextPack(ctx, f.viewer, f.app, rel.Sequence, ""); !codeIs(err, plxerr.InvalidFormat) {
		t.Errorf("a pack for no environment: %v", err)
	}
	f.promote(t, "production", rel.Sequence)
	f.run(t)
	_, raw, err = f.rel.TextPack(ctx, f.viewer, f.app, rel.Sequence, prod)
	if err != nil {
		t.Fatal(err)
	}
	verify("production", raw)

	back, err := f.rel.RollbackRelease(ctx, f.owner, f.app, prod, "", rel.Sequence, "")
	if err != nil {
		t.Fatal(err)
	}
	f.run(t)
	again, raw, err := f.rel.TextPack(ctx, f.viewer, f.app, back.Sequence, prod)
	if err != nil || string(again) != string(pack) {
		t.Fatalf("the pack of the rollback differs: %v", err)
	}
	verify("production", raw)
}

// environmentKey is the key that signs an environment's releases.
func (f *fixture) environmentKey(t *testing.T, env string) (ed25519.PublicKey, string) {
	t.Helper()
	keys, err := f.rel.RootKeys(context.Background(), f.owner.OrganizationID, f.envs[env].ID)
	i := slices.IndexFunc(keys, func(k release.RootKey) bool { return k.Role == updatemeta.RoleTargets })
	if err != nil || i < 0 {
		t.Fatalf("the keys of %s: %v", env, err)
	}
	return keys[i].PublicKey, keys[i].KeyID
}

// Verifies: USSD-021.
//
// An app without words for the page of a secret has no pack.
func TestNoTextPackWithoutWords_USSD_021(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	rel := f.releaseOfDevelopment(t)
	if _, _, err := f.rel.TextPack(context.Background(), f.viewer, f.app, rel.Sequence, f.envs["development"].ID); !codeIs(err, plxerr.ResourceNotFound) {
		t.Errorf("TextPack = %v", err)
	}
}
