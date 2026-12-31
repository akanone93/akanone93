// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"log/slog"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	gateway "github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const proofKey = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"

// keys are the keys of every app.
type keys struct{ textchantest.Keys }

func (k keys) NumberHash(ctx context.Context, organization, app, number string) (string, error) {
	key, _, err := k.SessionKey(ctx, organization, app)
	m := hmac.New(sha256.New, key)
	m.Write([]byte(number))
	return hex.EncodeToString(m.Sum(nil)), err
}

// routes open the shop on every short code.
type routes struct{}

func (routes) Resolve(context.Context, routing.Dial) (routing.Target, error) {
	return routing.Target{Kind: routing.KindApp, App: routing.AppRef{Organization: "org", App: appID, Environment: "production"}, Plugin: "shop"}, nil
}

func (routes) Settings(context.Context, routing.AppRef) (routing.Settings, error) {
	return routing.Settings{}, nil
}

// bank is the institution as the identity of a session asks it. It answers at
// once: its time and the network to it are not Plux's (NFR-052).
type bank struct {
	cache textchan.Cache
	vault vault
	key   *ecdh.PublicKey
	now   func() time.Time
}

func newBank(t testing.TB, shared textchan.Cache, now func() time.Time) *bank {
	t.Helper()
	block, err := aes.NewCipher(bytes.Repeat([]byte{5}, 32))
	if err != nil {
		t.Fatal(err)
	}
	seal, err := cipher.NewGCM(block)
	if err != nil {
		t.Fatal(err)
	}
	key, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	return &bank{cache: shared, vault: vault{seal}, key: key.PublicKey(), now: now}
}

// Open returns the person of a step (sessions.People).
func (b *bank) Open(_ context.Context, s sessions.Step, c session.Challenges) (*session.Identity, error) {
	return session.New(session.Deps{
		Delegate: b, Registry: b, SIM: b, Cache: b.cache, Auditor: b, Challenges: c, Sealer: b.vault, Settings: rules{s.Serving.Settings},
		ProofKey: proofKey, IdentifyWait: time.Second, Now: b.now, Logger: slog.New(slog.DiscardHandler),
	}, session.Scope{
		Organization: s.Organization, App: s.App, Environment: s.Environment, EnvironmentKey: "production", Session: s.Session,
		MSISDN: s.Number, NumberHash: s.Person, Channel: registry.ChannelUSSD,
	})
}

func (*bank) Identify(context.Context, delegate.Caller) (delegate.Identified, error) {
	return delegate.Identified{Known: true, UserID: "customer", Locale: "en"}, nil
}

// Verify accepts every PIN with a token that is bound as an institution binds
// it.
func (b *bank) Verify(_ context.Context, from delegate.Caller, _ delegate.Verification) (delegate.Verified, error) {
	now := b.now().Unix()
	claims, err := json.Marshal(map[string]any{
		"sid": from.Session, "cnf": map[string]any{"jkt": proofKey}, "iat": now, "exp": now + 60,
	})
	if err != nil {
		return delegate.Verified{}, err
	}
	return delegate.Verified{
		Outcome: delegate.OK, UserID: "customer", Lifetime: time.Minute,
		Token: delegate.NewToken("e30." + base64.RawURLEncoding.EncodeToString(claims) + ".c2ln"),
	}, nil
}

func (*bank) SetConsent(context.Context, delegate.Caller, bool) error { return nil }

func (b *bank) SealingKey(context.Context, session.App) (session.SealingKey, error) {
	return session.SealingKey{ID: "pin", Key: b.key}, nil
}

func (*bank) Exceptions(context.Context, session.App) ([]session.Exception, error) { return nil, nil }

func (*bank) RiskLimits(context.Context, session.App) ([]session.RiskLimit, error) { return nil, nil }

func (*bank) SIMSwap(context.Context, string) (adapter.SIMSwap, error) {
	return adapter.SIMSwap{Known: true}, nil
}

func (*bank) Record(context.Context, session.Record) error { return nil }

// vault seals what the identity keeps between two steps.
type vault struct{ cipher.AEAD }

func (v vault) Seal(plain []byte) ([]byte, error) {
	nonce := make([]byte, v.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return nil, err
	}
	return v.AEAD.Seal(nonce, nonce, plain, nil), nil
}

func (v vault) Open(sealed []byte) ([]byte, error) {
	n := v.NonceSize()
	return v.AEAD.Open(nil, sealed[:n], sealed[n:], nil)
}

// rules are the security settings of the release.
type rules struct{ from release.Settings }

func (r rules) Get(k settings.Key) settings.Value {
	v, _ := r.from.Get(k)
	return v
}

// calls are the way of one session to the institution's API.
type calls struct {
	upstream *upstream
	stall    func()
}

func (c calls) Call(ctx context.Context, r textrt.Call) (textrt.Response, error) {
	return c.upstream.call(ctx, r, c.stall)
}

func (calls) Invoke(context.Context, textrt.Invocation) (json.RawMessage, error) {
	return nil, errors.New("nothing is invoked")
}

func (calls) ContentChallenge(context.Context, textrt.Transaction) (string, []byte, error) {
	return "", nil, errors.New("no content")
}

func (calls) Challenge(context.Context, textrt.Transaction) (string, error) {
	return "", errors.New("nothing is approved")
}

// instance is one process of the ussd role. The zero value of all but the
// release and the upstream is what a single one has.
type instance struct {
	release  *textrt.Release
	upstream *upstream
	stall    func()
	cache    textchan.Cache
	now      func() time.Time
	// running is how many events are answered at once before new sessions are
	// turned away.
	running int
}

// newHandler returns the session handler of the role, with routing, the
// guards, the identity and the profiles, as the instance has it.
func newHandler(t testing.TB, i instance) *sessions.Handler {
	t.Helper()
	if i.cache == nil {
		i.cache = cache.NewMemory(nil)
	}
	if i.now == nil {
		i.now = time.Now
	}
	h, err := sessions.New(sessions.Options{
		Routes: routes{}, Releases: releases{i.release}, Cache: i.cache, Keys: keys{}, IndexKey: bytes.Repeat([]byte{7}, 32),
		Limits: limits.Defaults(), MaxRunning: i.running, Now: i.now,
		Log: slog.New(slog.NewTextHandler(t.Output(), &slog.HandlerOptions{Level: slog.LevelWarn})),
		Parts: sessions.Parts{
			People: newBank(t, i.cache, i.now), NewID: rand.Text,
			Upstream: func(gateway.Session) (sessions.Calls, error) { return calls{upstream: i.upstream, stall: i.stall}, nil },
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		ctx, cancel := context.WithTimeout(context.WithoutCancel(t.Context()), 10*time.Second)
		defer cancel()
		if err := h.Drain(ctx); err != nil {
			t.Error(err)
		}
	})
	return h
}
