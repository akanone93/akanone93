// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"maps"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// Verifies: USSD-022.
func TestTokenIsBound_USSD_022(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	now := w.clock.Now().Unix()
	good := map[string]any{"sid": "s-1", "cnf": map[string]any{"jkt": proofKey}, "iat": now, "exp": now + 300}
	for _, c := range []struct {
		name   string
		change map[string]any
		// raw stands for the whole token.
		raw  string
		want plxerr.Code
	}{
		{name: "as it should be"},
		{name: "the longest lifetime there is", change: map[string]any{"exp": now + 300}},
		{name: "a second longer", change: map[string]any{"exp": now + 301}, want: plxerr.SessionTokenInvalid},
		{name: "another session", change: map[string]any{"sid": "s-2"}, want: plxerr.SessionTokenInvalid},
		{name: "no session", change: map[string]any{"sid": nil}, want: plxerr.SessionTokenInvalid},
		{name: "the session under another name", change: map[string]any{"sid": nil, "SID": "s-1"}, want: plxerr.SessionTokenInvalid},
		{name: "another runtime", change: map[string]any{"cnf": map[string]any{"jkt": "other"}}, want: plxerr.SessionTokenInvalid},
		{name: "no runtime", change: map[string]any{"cnf": nil}, want: plxerr.SessionTokenInvalid},
		{name: "a runtime of another kind", change: map[string]any{"cnf": proofKey}, want: plxerr.SessionTokenInvalid},
		{name: "no end", change: map[string]any{"exp": nil}, want: plxerr.SessionTokenInvalid},
		{name: "no beginning", change: map[string]any{"iat": nil}, want: plxerr.SessionTokenInvalid},
		{name: "ended already", change: map[string]any{"iat": now - 300, "exp": now}, want: plxerr.SessionTokenInvalid},
		{name: "the clock of the institution runs ahead", change: map[string]any{"iat": now + 60, "exp": now + 360}},
		{name: "it begins later", change: map[string]any{"iat": now + 61, "exp": now + 361}, want: plxerr.SessionTokenInvalid},
		{name: "an end before the beginning", change: map[string]any{"iat": now + 30, "exp": now + 20}, want: plxerr.SessionTokenInvalid},
		{name: "opaque", raw: "opaque", want: plxerr.SessionTokenInvalid},
		{name: "claims in no base64", raw: "e30.§.c2ln", want: plxerr.SessionTokenInvalid},
		{name: "claims in no JSON", raw: "e30.e30x.c2ln", want: plxerr.SessionTokenInvalid},
	} {
		claims := maps.Clone(good)
		maps.Copy(claims, c.change)
		maps.DeleteFunc(claims, func(_ string, v any) bool { return v == nil })
		answer := delegate.Verified{Outcome: delegate.OK, UserID: userID, Token: token(claims), Lifetime: 5 * time.Minute}
		if c.raw != "" {
			answer.Token = delegate.NewToken(c.raw)
		}
		deps := w.deps
		deps.Delegate = scripted{answer: answer}
		i, err := session.New(deps, scope("s-1"))
		if err != nil {
			t.Fatal(err)
		}
		_, err = i.VerifyPIN(t.Context(), goodPIN)
		expect(t, c.name, err, c.want)
		got, err := i.Token()
		expect(t, c.name+": the token", err, 0)
		if held := got.Reveal() == answer.Token.Reveal(); held != (c.want == 0) || i.Identified().Authenticated != held {
			t.Errorf("%s: the session does not agree with the check", c.name)
		}
	}
}

// Verifies: USSD-022.
func TestTokenEnds_USSD_022(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name string
		// lifetime is what expiresIn says, exp what the token says.
		lifetime, exp, ends time.Duration
	}{
		{"with its own end", 5 * time.Minute, 2 * time.Minute, 2 * time.Minute},
		{"when the institution says", time.Minute, 5 * time.Minute, time.Minute},
	} {
		w := newWorld(t, delegatetest.Options{})
		now := w.clock.Now()
		w.deps.Delegate = scripted{answer: delegate.Verified{Outcome: delegate.OK, UserID: userID, Lifetime: c.lifetime, Token: token(map[string]any{
			"sid": "s-1", "cnf": map[string]any{"jkt": proofKey}, "iat": now.Unix(), "exp": now.Add(c.exp).Unix(),
		})}}
		i := w.begin("s-1")
		if got, err := i.Token(); err != nil || got.Reveal() != "" {
			t.Errorf("%s: there is a token before the PIN", c.name)
		}
		_, err := i.VerifyPIN(t.Context(), goodPIN)
		expect(t, c.name, err, 0)
		w.clock.Add(c.ends - time.Millisecond)
		if got, err := i.Token(); err != nil || got.Reveal() == "" {
			t.Errorf("%s: the token ended early", c.name)
		}
		w.clock.Add(time.Millisecond)
		for range 2 {
			got, err := i.Token()
			expect(t, c.name+": after the end", err, plxerr.SessionTokenInvalid)
			if got.Reveal() != "" || i.Identified().Authenticated || len(i.Factors()) != 0 {
				t.Errorf("%s: the PIN still counts after its token", c.name)
			}
		}
	}
}

// Verifies: USSD-022.
func TestStateContinuesTheSession_USSD_022(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	first := w.begin("s-1")
	first.Identify(t.Context())
	_, err := first.VerifyPIN(t.Context(), goodPIN)
	expect(t, "sign in", err, 0)
	held, err := first.Token()
	expect(t, "token", err, 0)
	sealed, err := first.State()
	if err != nil {
		t.Fatal(err)
	}
	if leaks(string(sealed), held.Reveal()) {
		t.Error("the state is not sealed")
	}

	next := w.begin("s-1")
	expect(t, "the next step", next.Restore(sealed), 0)
	if got, err := next.Token(); err != nil || got.Reveal() != held.Reveal() || !next.Identified().Authenticated {
		t.Error("the next step does not have the token")
	}

	// Another runtime cannot prove that it may use the token.
	w.deps.ProofKey = "another-key"
	other := w.begin("s-1")
	expect(t, "another runtime", other.Restore(sealed), 0)
	_, err = other.Token()
	expect(t, "its token", err, plxerr.SessionTokenInvalid)
	if other.Identified().Authenticated {
		t.Error("the person is signed in on a runtime that has no token")
	}

	expect(t, "another session", w.begin("s-2").Restore(sealed), plxerr.SessionTokenInvalid)
	s := scope("s-1")
	s.NumberHash = "another"
	stranger, err := session.New(w.deps, s)
	if err != nil {
		t.Fatal(err)
	}
	expect(t, "another number", stranger.Restore(sealed), plxerr.SessionTokenInvalid)
	expect(t, "a state that does not open", w.begin("s-1").Restore([]byte("x")), plxerr.TextSessionStateUnavailable)
	junk, _ := w.deps.Sealer.Seal([]byte(`{"v":2}`))
	expect(t, "another format", w.begin("s-1").Restore(junk), plxerr.TextSessionStateUnavailable)
}
