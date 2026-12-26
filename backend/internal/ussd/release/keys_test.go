// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"errors"
	"strings"
	"testing"
	"time"

	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/textchan"
)

// The engine of the text channels takes its keys from here.
var _ textchan.Keys = (*ChannelKeys)(nil)

// addKey makes a new current text-channel key of the app.
func (a *fakeAPI) addKey(id string, at time.Time) {
	a.t.Helper()
	key := make([]byte, 32)
	if _, err := rand.Read(key); err != nil {
		a.t.Fatal(err)
	}
	sent := &runtimepb.ChannelKey{Id: id, Key: a.wrap(key, bundle.ChannelKeyInfo(testRuntime, testApp, id)), CreatedAt: timestamppb.New(at)}
	a.mu.Lock()
	defer a.mu.Unlock()
	a.content = append(a.content, key)
	a.keys = append([]*runtimepb.ChannelKey{sent}, a.keys...)
}

func keysOf(t *testing.T, g *rig) *ChannelKeys {
	t.Helper()
	k, err := NewChannelKeys(g.client, g.keys)
	if err != nil {
		t.Fatal(err)
	}
	return k
}

// Verifies: USSD-033.
// Each purpose has a key of its own, older keys open what was sealed before a
// rotation, and the keys are asked for again after ten minutes.
func TestChannelKeysByPurpose_USSD_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	g.api.addKey("k1", g.clock.now())
	k, ctx := keysOf(t, g), context.Background()
	session, id, err := k.SessionKey(ctx, testOrg, testApp)
	if err != nil || id != "k1" || len(session) != 32 {
		t.Fatalf("session key %q of %d bytes: %v", id, len(session), err)
	}
	records, id, err := k.UserDataKey(ctx, testOrg, testApp)
	if err != nil || id != "k1" || len(records) != 32 || bytes.Equal(records, session) || bytes.Equal(session, g.api.content[0]) {
		t.Errorf("the purposes share a key: %v", err)
	}
	g.api.addKey("k2", g.clock.now().Add(time.Second))
	if _, id, _ = k.SessionKey(ctx, testOrg, testApp); id != "k1" || g.api.count("GetChannelKeys") != 1 {
		t.Errorf("key %q after %d calls", id, g.api.count("GetChannelKeys"))
	}
	// Another instance has sealed with the new key already.
	if _, err := k.OpenKey(ctx, testOrg, testApp, "k2"); err != nil || g.api.count("GetChannelKeys") != 2 {
		t.Errorf("the new key after %d calls: %v", g.api.count("GetChannelKeys"), err)
	}
	if old, err := k.OpenKey(ctx, testOrg, testApp, "k1"); err != nil || !bytes.Equal(old, session) {
		t.Errorf("the old session key changed: %v", err)
	}
	if old, err := k.OpenUserDataKey(ctx, testOrg, testApp, "k1"); err != nil || !bytes.Equal(old, records) {
		t.Errorf("the old user-data key changed: %v", err)
	}
	_, err = k.OpenKey(ctx, testOrg, testApp, "k3")
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
	asked := g.api.count("GetChannelKeys")
	g.clock.pass(keyTTL)
	if _, id, err = k.SessionKey(ctx, testOrg, testApp); err != nil || id != "k2" || g.api.count("GetChannelKeys") != asked+1 {
		t.Errorf("key %q after ten minutes: %v", id, err)
	}
	g.api.set(func() { g.api.down = true })
	g.clock.pass(keyTTL)
	_, _, err = k.SessionKey(ctx, testOrg, testApp)
	g.wantCode(err, plxerr.TextSessionStateUnavailable)
}

// Verifies: USSD-033.
// A key that was wrapped for something else does not open.
func TestChannelKeyForAnotherPurpose_USSD_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	key := bytes.Repeat([]byte{7}, 32)
	for name, info := range map[string][]byte{
		"another key's ID": bundle.ChannelKeyInfo(testRuntime, testApp, "k2"),
		"another app":      bundle.ChannelKeyInfo(testRuntime, "other", "k1"),
		"a content key":    bundle.RuntimeKeyInfo(testRuntime, testApp, testKey, 1),
	} {
		g.api.set(func() { g.api.keys = []*runtimepb.ChannelKey{{Id: "k1", Key: g.api.wrap(key, info)}} })
		if _, _, err := keysOf(t, g).SessionKey(context.Background(), testOrg, testApp); !errors.Is(err, plxerr.Sentinel(plxerr.ConfidentialKeyUnavailable)) {
			t.Errorf("%s: %v", name, err)
		}
	}
	g.api.set(func() { g.api.keys = nil })
	if _, _, err := keysOf(t, g).SessionKey(context.Background(), testOrg, testApp); err == nil {
		t.Error("a key without one having been given")
	}
}

// Verifies: USSD-033, USSD-034.
// A number has one pseudonym in an app, before and after a rotation and in
// every process, and it is not the number's plain hash.
func TestNumberHashIsStable_USSD_033(t *testing.T) {
	t.Parallel()
	const number = "+251911234567"
	g := newRig(t)
	g.api.addKey("k1", g.clock.now())
	k, ctx := keysOf(t, g), context.Background()
	first, err := k.NumberHash(ctx, testOrg, testApp, number)
	if err != nil || len(first) != 64 || first == UserHash(number) {
		t.Fatalf("hash of %d characters: %v", len(first), err)
	}
	if other, err := k.NumberHash(ctx, testOrg, testApp, "+251911234568"); err != nil || other == first {
		t.Errorf("two numbers share a hash: %v", err)
	}
	g.api.addKey("k2", g.clock.now().Add(time.Hour))
	if again, err := keysOf(t, g).NumberHash(ctx, testOrg, testApp, number); err != nil || again != first {
		t.Errorf("the rotation changed the hash: %v", err)
	}
	for _, bad := range []string{"0911234567", "251911234567", "+251 911 234567", ""} {
		if _, err := k.NumberHash(ctx, testOrg, testApp, bad); err == nil || bad != "" && strings.Contains(err.Error(), bad) {
			t.Error("a number in another form was accepted, or is in the error")
		}
	}
	if !userHashPattern.MatchString(UserHash(first)) {
		t.Error("the caller's hash is not one For accepts")
	}
	if strings.Contains(g.log.String(), number[1:]) {
		t.Error("the number is in the log")
	}
}

// Verifies: USSD-033.
// The secrets of a connection open only for this runtime, this connection and
// their version, and are asked for each time.
func TestConnectionSecrets_USSD_033(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	k, ctx := keysOf(t, g), context.Background()
	const id, kind = "conn-1", runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER
	seal := func(runtime, connection, bound string, plain string) *runtimepb.GetConnectionSecretsResponse {
		key := bytes.Repeat([]byte{9}, 32)
		block, err := aes.NewCipher(key)
		if err != nil {
			t.Fatal(err)
		}
		aead, err := cipher.NewGCM(block)
		if err != nil {
			t.Fatal(err)
		}
		nonce := make([]byte, aead.NonceSize())
		if _, err := rand.Read(nonce); err != nil {
			t.Fatal(err)
		}
		return &runtimepb.GetConnectionSecretsResponse{
			Version: 12, Key: g.api.wrap(key, bundle.ConnectionKeyInfo(runtime, connection)),
			Nonce: nonce, Ciphertext: aead.Seal(nil, nonce, []byte(plain), []byte(bound)),
		}
	}
	const values = `{"apiKey":"s3cret-value"}`
	g.api.set(func() { g.api.secrets = seal(testRuntime, id, id+"\x0012", values) })
	for range 2 {
		got, version, err := k.ConnectionSecrets(ctx, kind, id)
		if err != nil || version != 12 || len(got) != 1 || got["apiKey"] != "s3cret-value" {
			t.Fatalf("version %d, %d secrets: %v", version, len(got), err)
		}
	}
	if g.api.count("GetConnectionSecrets") != 2 {
		t.Error("the secrets were kept")
	}
	for name, msg := range map[string]*runtimepb.GetConnectionSecretsResponse{
		"another runtime":    seal("other", id, id+"\x0012", values),
		"another connection": seal(testRuntime, "conn-2", "conn-2\x0012", values),
		"another version":    seal(testRuntime, id, id+"\x0011", values),
		"not an object":      seal(testRuntime, id, id+"\x0012", `["s3cret-value"]`),
		"no nonce":           {Version: 12, Key: g.api.wrap(bytes.Repeat([]byte{9}, 32), bundle.ConnectionKeyInfo(testRuntime, id))},
	} {
		g.api.set(func() { g.api.secrets = msg })
		if got, _, err := k.ConnectionSecrets(ctx, kind, id); got != nil || !isUnverified(err) || strings.Contains(err.Error(), "s3cret") {
			t.Errorf("%s: %v", name, err)
		}
	}
}
