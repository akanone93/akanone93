// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package bundle

import (
	"bytes"
	"crypto/ecdh"
	"crypto/rand"
	"encoding/hex"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// unavailable reports whether err is the error of a content key that does
// not unwrap.
func unavailable(err error) bool {
	code, ok := plxerr.CodeOf(err)
	return ok && code == plxerr.ConfidentialKeyUnavailable
}

// The info is a contract between the server that wraps and the runtime that
// opens, so its bytes are pinned.
//
// Verifies: USSD-033.
func TestRuntimeKeyInfoBytes_USSD_033(t *testing.T) {
	t.Parallel()
	want := "plux/runtime-content-key/v1" +
		"\x00\x00\x00\x04rt-1" + "\x00\x00\x00\x05app-1" + "\x00\x00\x00\x0aproduction" + "\x00\x00\x00\x0242"
	if got := RuntimeKeyInfo("rt-1", "app-1", "production", 42); string(got) != want {
		t.Errorf("info = %q, want %q", got, want)
	}
	// The lengths keep the parts apart, whatever bytes they hold.
	seen := map[string]bool{}
	for _, parts := range [][3]string{{"ab", "c", "d"}, {"a", "bc", "d"}, {"a", "b", "cd"}, {"abc", "", "d"}, {"a\x00b", "c", ""}, {"a", "b\x00c", ""}} {
		seen[string(RuntimeKeyInfo(parts[0], parts[1], parts[2], 1))] = true
	}
	if len(seen) != 6 {
		t.Errorf("%d different infos, want 6", len(seen))
	}
}

// One key pair receives a content key as a device and as a runtime; the two
// never open as each other, nor for another runtime, app, environment or
// release.
//
// Verifies: USSD-033, SEC-053.
func TestContentKeyIsForADeviceOrARuntime_USSD_033(t *testing.T) {
	t.Parallel()
	recipient, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	device := KeyInfo("id-1", "app-1", "production", 7)
	runtime := RuntimeKeyInfo("id-1", "app-1", "production", 7)
	for _, tc := range []struct {
		name       string
		wrap, open []byte
		opens      bool
	}{
		{"a runtime's own", runtime, runtime, true},
		{"a device's own", device, device, true},
		{"a device's as a runtime's", device, runtime, false},
		{"a runtime's as a device's", runtime, device, false},
		{"another runtime's", runtime, RuntimeKeyInfo("id-2", "app-1", "production", 7), false},
		{"another app's", runtime, RuntimeKeyInfo("id-1", "app-2", "production", 7), false},
		{"another environment's", runtime, RuntimeKeyInfo("id-1", "app-1", "staging", 7), false},
		{"another release's", runtime, RuntimeKeyInfo("id-1", "app-1", "production", 8), false},
	} {
		w, err := WrapContentKey(testKey(), recipient.PublicKey(), tc.wrap, nil)
		if err != nil {
			t.Fatal(err)
		}
		got, err := UnwrapContentKey(w, recipient, tc.open)
		if tc.opens {
			if err != nil || !bytes.Equal(got, testKey()) {
				t.Errorf("%s: %v", tc.name, err)
			}
			continue
		}
		if got != nil || !unavailable(err) {
			t.Errorf("%s: %v, want %v", tc.name, err, plxerr.ConfidentialKeyUnavailable)
		}
	}
}

// Verifies: USSD-032, USSD-033.
func TestUnwrapWithSecret_USSD_032(t *testing.T) {
	t.Parallel()
	recipient, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	info := RuntimeKeyInfo("rt-1", "app-1", "production", 7)
	w, err := WrapContentKey(testKey(), recipient.PublicKey(), info, nil)
	if err != nil {
		t.Fatal(err)
	}
	ephemeral, err := ecdh.P256().NewPublicKey(w.EphemeralPublicKey)
	if err != nil {
		t.Fatal(err)
	}
	secret, err := recipient.ECDH(ephemeral)
	if err != nil {
		t.Fatal(err)
	}
	kept := bytes.Clone(secret)
	if got, err := UnwrapWithSecret(w, recipient.PublicKey(), secret, info); err != nil || !bytes.Equal(got, testKey()) {
		t.Fatalf("the content key does not open: %v", err)
	}
	if !bytes.Equal(secret, kept) {
		t.Error("the caller's secret was changed")
	}
	other, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	p384, err := ecdh.P384().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	wrong := bytes.Clone(secret)
	wrong[0] ^= 1
	cut := WrappedKey{EphemeralPublicKey: w.EphemeralPublicKey, Wrapped: w.Wrapped[:16]}
	for name, tc := range map[string]struct {
		w         WrappedKey
		recipient *ecdh.PublicKey
		secret    []byte
	}{
		"no recipient":      {w, nil, secret},
		"a P-384 recipient": {w, p384.PublicKey(), secret},
		"another recipient": {w, other.PublicKey(), secret},
		"another secret":    {w, recipient.PublicKey(), wrong},
		"a short secret":    {w, recipient.PublicKey(), secret[:31]},
		"no secret":         {w, recipient.PublicKey(), nil},
		"a cut key":         {cut, recipient.PublicKey(), secret},
	} {
		got, err := UnwrapWithSecret(tc.w, tc.recipient, tc.secret, info)
		if got != nil || !unavailable(err) {
			t.Errorf("%s: %v, want %v", name, err, plxerr.ConfidentialKeyUnavailable)
			continue
		}
		for _, hidden := range [][]byte{secret, wrong, testKey()} {
			if strings.Contains(err.Error(), hex.EncodeToString(hidden)) || strings.Contains(err.Error(), string(hidden)) {
				t.Errorf("%s: the error carries key material", name)
			}
		}
	}
}

// Verifies: USSD-033.
// The key of a text channel is bound to its runtime, app and identifier, and
// never shares a derivation with a content key.
func TestChannelKeyInfo_USSD_033(t *testing.T) {
	t.Parallel()
	want := "plux/runtime-channel-key/v1\x00\x00\x00\x04rt-1\x00\x00\x00\x05app-1\x00\x00\x00\x02k1"
	if got := ChannelKeyInfo("rt-1", "app-1", "k1"); string(got) != want {
		t.Errorf("the info = %q, want %q", got, want)
	}
	if bytes.Equal(ChannelKeyInfo("a", "bc", "k"), ChannelKeyInfo("ab", "c", "k")) {
		t.Error("two different bindings give one info")
	}
	want = "plux/runtime-connection-key/v1\x00\x00\x00\x04rt-1\x00\x00\x00\x02c1"
	if got := ConnectionKeyInfo("rt-1", "c1"); string(got) != want {
		t.Errorf("the info of a connection = %q, want %q", got, want)
	}
}
