// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package function_test

import (
	"context"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// textAccess admits AL0 only, unless it has an exception.
type textAccess struct {
	exception bool
	claims    []byte
	asked     []string
}

func (a *textAccess) Admit(_ context.Context, need string) error {
	a.asked = append(a.asked, need)
	if need != "AL0" && !a.exception {
		return plxerr.New(plxerr.ChannelNotAllowed, "no exception")
	}
	return nil
}

func (a *textAccess) UserClaims(context.Context) ([]byte, error) { return a.claims, nil }

// textCall invokes as a session of a text channel.
func (r *rig) textCall(a *textAccess, session string, c function.Call) (function.Result, error) {
	d := r.dev
	d.DeviceID, d.Assurance = "", "AL0"
	return r.inv.Invoke(context.Background(), function.Caller{Device: d, Text: &function.TextSession{Subject: session, Access: a}}, c)
}

// A text session runs a function that is placed on the device, in the runner
// and with what a phone would give it: the device's time and memory, and no
// capability, variable or call of the server. A device still cannot.
//
// Verifies: CHN-025.
func TestInvokeDevicePlacedForText_CHN_025(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	r.cat.add("fees.quote", 1, function.PlacementDevice, function.Declaration{
		Env: []string{"REGION"}, Capabilities: function.Capabilities{HTTP: []string{"api.example.com"}, Claims: true, Secrets: []string{"key"}},
	})
	a := &textAccess{claims: []byte(`{"sub":"u1"}`)}
	res, err := r.textCall(a, "text:r:s", function.Call{Function: "fees.quote", Version: 1, Input: []byte(`{"amount":1}`)})
	if err != nil || string(res.Output) != `{"ok":true}` {
		t.Fatalf("%+v, %v", res, err)
	}
	got, l := r.runner.last(), r.runner.last().GetLimits()
	if string(got.GetInput()) != `{"amount":1}` || got.GetAssuranceLevel() != "AL0" {
		t.Errorf("input %s at %s", got.GetInput(), got.GetAssuranceLevel())
	}
	if int64(l.GetTimeoutMs()) != r.limits.Get(limits.FunctionDeviceTimeout) || int64(l.GetMemoryBytes()) != r.limits.Get(limits.FunctionDeviceMemory) || //nolint:gosec // small values
		int64(l.GetOutputBytes()) != r.limits.Get(limits.FunctionOutputSize) || l.GetHttpCalls() != 0 || l.GetCallDepth() != 0 { //nolint:gosec // as above
		t.Errorf("limits %v", l)
	}
	if c := got.GetCapabilities(); len(c.GetHttpDomains())+len(c.GetSecrets())+len(c.GetFunctions()) != 0 || c.GetKv() || c.GetClaims() || got.GetClaims() != nil || len(r.cat.envAsked) != 0 {
		t.Errorf("capabilities %v, claims %q, variables %v", c, got.GetClaims(), r.cat.envAsked)
	}
	before := r.runner.calls()
	if _, err := r.call("fees.quote", 1, `{}`); code(err) != plxerr.FunctionNotFound || r.runner.calls() != before {
		t.Errorf("a device ran it on the server: %v", err)
	}
	// The default of the environment is for functions of the server.
	if len(a.asked) != 1 || a.asked[0] != "AL0" {
		t.Errorf("asked for %v", a.asked)
	}
}

// What only a device can give, or keep, refuses a text session before the
// function runs; every other check is the one of a device.
//
// Verifies: CHN-025, USSD-026.
func TestInvokeTextRefusals_CHN_025(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name      string
		placement function.Placement
		decl      function.Declaration
		exception bool
		unpinned  bool
		want      plxerr.Code
	}{
		{name: "a server function that needs no level", placement: function.PlacementServer, decl: function.Declaration{Assurance: "AL0"}},
		{name: "the environment's default level", placement: function.PlacementServer, want: plxerr.ChannelNotAllowed},
		{name: "a level with an exception", placement: function.PlacementServer, decl: function.Declaration{Assurance: "AL2"}, exception: true},
		{name: "a device function that declares a level", placement: function.PlacementDevice, decl: function.Declaration{Assurance: "AL1"}, want: plxerr.ChannelNotAllowed},
		{name: "an attestation, in spite of an exception", placement: function.PlacementServer, decl: function.Declaration{Attestation: true}, exception: true, want: plxerr.AssuranceInsufficient},
		{name: "a signed transaction", placement: function.PlacementServer, decl: function.Declaration{SCA: true}, exception: true, want: plxerr.ChannelElementRefused},
		{name: "values kept on the device", placement: function.PlacementDevice, decl: function.Declaration{Capabilities: function.Capabilities{KV: true}}, want: plxerr.ChannelElementRefused},
		{name: "values kept on the server", placement: function.PlacementServer, decl: function.Declaration{Assurance: "AL0", Capabilities: function.Capabilities{KV: true}}},
		{name: "a version no release pins", placement: function.PlacementDevice, unpinned: true, want: plxerr.FunctionNotFound},
	} {
		r := newRig(t, func(r *rig, o *function.InvokerOptions) { o.DevPins = &devPins{} })
		r.cat.add(charge, 1, tc.placement, tc.decl)
		if tc.unpinned {
			delete(r.cat.pins, key(charge, 1))
		}
		_, err := r.textCall(&textAccess{exception: tc.exception}, "text:r:s", function.Call{Function: charge, Version: 1})
		if code(err) != tc.want {
			t.Errorf("%s: %v, want %v", tc.name, err, tc.want)
		}
		if ran := r.runner.calls() == 1; ran != (tc.want == 0) {
			t.Errorf("%s: ran %v", tc.name, ran)
		}
	}
}

// A session has its own rate and its own idempotency keys, and its verified
// person reaches a function that may know them.
//
// Verifies: CHN-025, USSD-022.
func TestInvokeTextSubject_CHN_025(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	r.cat.add(charge, 1, function.PlacementServer, function.Declaration{Assurance: "AL0", Capabilities: function.Capabilities{Claims: true}})
	a := &textAccess{claims: []byte(`{"sub":"u7"}`)}
	call := function.Call{Function: charge, Version: 1, Input: []byte(`{}`), IdempotencyKey: "step-1"}
	for i, tc := range []struct {
		session  string
		replayed bool
		runs     int
	}{{"text:r:one", false, 1}, {"text:r:one", true, 1}, {"text:r:two", false, 2}} {
		res, err := r.textCall(a, tc.session, call)
		if err != nil || res.Replayed != tc.replayed || r.runner.calls() != tc.runs {
			t.Fatalf("call %d: %+v, %d runs, %v", i, res, r.runner.calls(), err)
		}
	}
	if got := string(r.runner.last().GetClaims()); got != `{"sub":"u7"}` || len(r.users.asked) != 0 {
		t.Errorf("claims %s, and a device's token was looked for: %v", got, r.users.asked)
	}
	r.tighten(t, limits.FunctionInvocationsPerMinutePerDevice, 2)
	if _, err := r.textCall(a, "text:r:one", call); code(err) != plxerr.FunctionRateLimited {
		t.Errorf("the third call of a session: %v", err)
	}
	if _, err := r.textCall(a, "text:r:two", call); err != nil {
		t.Errorf("another session: %v", err)
	}
}
