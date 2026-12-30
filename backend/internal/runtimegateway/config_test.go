// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// configs is the configuration of the environment env-1.
type configs struct {
	stored gateway.StoredConfig
	err    error
}

func (c *configs) Epoch(context.Context, string, string) (int64, error) {
	return c.stored.Epoch, c.err
}

func (c *configs) Load(_ context.Context, organization, environment string) (gateway.StoredConfig, error) {
	if organization != "org-1" || environment != "env-1" {
		return gateway.StoredConfig{}, errors.New("another environment")
	}
	return c.stored, c.err
}

// configured is a gateway whose environment has a configuration.
func configured(t *testing.T, c *configs, epochs cache.Cache) *rig {
	t.Helper()
	return newRig(t, func(_ *rig, o *runtimegateway.Options) {
		o.Configs = &gateway.ConfigResolver{Source: c, Cache: epochs}
	})
}

// A session reads the live values of its environment, each in its type. A
// server-bound value, a sensitive one and an unknown key answer alike, so
// nobody learns what the server holds.
//
// Verifies: DAT-090, DAT-094, CHN-019.
func TestReadConfig_DAT_094(t *testing.T) {
	t.Parallel()
	r := configured(t, &configs{stored: gateway.StoredConfig{Epoch: 4, LiveEpoch: 3, Values: []gateway.StoredValue{
		{Key: "banner", Tier: gateway.TierLive, Type: gateway.TypeString, Text: `say "hello"`},
		{Key: "feeRate", Tier: gateway.TierLive, Type: gateway.TypeDecimal, Strict: true, Text: "0.0150"},
		{Key: "most", Tier: gateway.TierLive, Type: gateway.TypeInteger, Text: "9007199254740993"},
		{Key: "open", Tier: gateway.TierLive, Type: gateway.TypeBoolean, Text: "true"},
		{Key: "pool", Tier: gateway.TierServerBound, Type: gateway.TypeString, Text: "POOL-SECRET"},
		{Key: "apiKey", Tier: gateway.TierServerBound, Type: gateway.TypeString, Sensitive: true, Text: "KEY-SECRET"},
	}}}, cache.NewMemory(time.Now))
	h := r.host(upstream.Evidence{}, nil)
	for key, want := range map[string][2]string{
		"banner": {"string", `"say \"hello\""`}, "feeRate": {"decimal", `"0.0150"`}, "most": {"int", "9007199254740993"}, "open": {"bool", "true"},
	} {
		if v, err := h.ReadConfig(t.Context(), key); err != nil || v.Type != want[0] || string(v.Value) != want[1] {
			t.Errorf("%s is %s %s, %v; want %v", key, v.Type, v.Value, err, want)
		}
	}
	var refused []string
	for _, key := range []string{"pool", "apiKey", "nothing", ""} {
		v, err := h.ReadConfig(t.Context(), key)
		if code(err) != plxerr.LiveConfigUnavailable || v.Value != nil {
			t.Errorf("%q: %v, want PLX-6068", key, err)
			continue
		}
		refused = append(refused, err.Error())
	}
	for _, text := range refused {
		if text != refused[0] {
			t.Errorf("two refusals differ: %q and %q", text, refused[0])
		}
	}
	if log := r.log.String(); strings.Contains(log, "SECRET") || strings.Contains(log, "hello") {
		t.Error("the log has a value")
	}
}

// A value is read as it is now, and not at all when that is not known. A
// runtime reads nothing of an app or an environment it does not serve, nor
// without its enrolment.
//
// Verifies: DAT-092, USSD-022, SEC-053.
func TestReadConfig_Refusals_DAT_092(t *testing.T) {
	t.Parallel()
	at := func(epoch int64, text string) gateway.StoredConfig {
		return gateway.StoredConfig{Epoch: epoch, Values: []gateway.StoredValue{{Key: "banner", Tier: gateway.TierLive, Type: gateway.TypeString, Text: text}}}
	}
	c, epochs := &configs{stored: at(1, "old")}, cache.NewMemory(time.Now)
	r := configured(t, c, epochs)
	h := r.host(upstream.Evidence{}, nil)
	if v, err := h.ReadConfig(t.Context(), "banner"); err != nil || string(v.Value) != `"old"` {
		t.Fatalf("%s, %v", v.Value, err)
	}
	c.stored = at(2, "new")
	if err := epochs.Set(t.Context(), gateway.EpochKey("app-1", "env-1"), []byte("2"), time.Minute); err != nil {
		t.Fatal(err)
	}
	if v, err := h.ReadConfig(t.Context(), "banner"); err != nil || string(v.Value) != `"new"` {
		t.Errorf("after a change: %s, %v", v.Value, err)
	}
	for name, edit := range map[string]func(*upstream.ClientOptions, *upstream.Session){
		"another app":         func(_ *upstream.ClientOptions, s *upstream.Session) { s.AppID = "app-2" },
		"another environment": func(_ *upstream.ClientOptions, s *upstream.Session) { s.EnvironmentID = "env-2" },
		"another runtime":     func(o *upstream.ClientOptions, _ *upstream.Session) { o.RuntimeID = "runtime-2" },
	} {
		if v, err := r.host(upstream.Evidence{}, edit).ReadConfig(t.Context(), "banner"); code(err) != plxerr.ServerRuntimeRefused || v.Value != nil {
			t.Errorf("%s: %v, want PLX-6309", name, err)
		}
	}
	r = configured(t, &configs{err: errors.New("the database is away")}, cache.NewMemory(time.Now))
	if _, err := r.host(upstream.Evidence{}, nil).ReadConfig(t.Context(), "banner"); code(err) != plxerr.ConfigStoreUnavailable {
		t.Errorf("without the epoch: %v, want PLX-6069", err)
	}
	if _, err := newRig(t, nil).host(upstream.Evidence{}, nil).ReadConfig(t.Context(), "banner"); code(err) != plxerr.LiveConfigUnavailable {
		t.Errorf("a process without configuration: %v, want PLX-6068", err)
	}
}
