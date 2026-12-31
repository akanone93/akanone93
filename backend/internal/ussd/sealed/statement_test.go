// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sealed

import (
	"crypto/ecdsa"
	"crypto/sha256"
	"errors"
	"math/big"
	"strings"
	"testing"
	"time"
)

func claim() Claim {
	return Claim{Kind: KindSecret, Session: "gws_0123456789abcdefghijkl", Hash: sha256.Sum256([]byte("envelope")), Network: "et", ID: "st_01", At: testTime}
}

func signed(t *testing.T, n Naming, c Claim) string {
	t.Helper()
	s, err := NewSigner(gatewayKey(t), "gw-1", n)
	if err != nil {
		t.Fatal(err)
	}
	text, err := s.Sign(c)
	if err != nil {
		t.Fatal(err)
	}
	return text
}

// Verifies: USSD-021 — what the gateway signs is what the application reads,
// for as long as it holds and for nobody else.
func TestStatement_USSD_021(t *testing.T) {
	t.Parallel()
	key := &gatewayKey(t).PublicKey
	dialled := claim()
	dialled.Kind, dialled.Network = KindStart, ""
	for _, want := range []Claim{claim(), dialled} {
		// A signature is random; its second half must be the low one each time.
		for range 16 {
			got, err := Verify(signed(t, naming(), want), key, "gw-1", naming(), testTime.Add(time.Second), 0)
			got.At, want.At = got.At.UTC(), testTime.Truncate(time.Millisecond)
			if err != nil || got != want {
				t.Fatalf("got %+v, %v; want %+v", got, err, want)
			}
		}
	}

	text := signed(t, naming(), claim())
	parts := strings.Split(text, ".")
	sig, err := b64.DecodeString(parts[2])
	if err != nil {
		t.Fatal(err)
	}
	high := new(big.Int).Sub(key.Params().N, new(big.Int).SetBytes(sig[32:]))
	other, err := ecdsa.ParseRawPrivateKey(key.Curve, scalar(0x51))
	if err != nil {
		t.Fatal(err)
	}
	changed := func(f func(*Naming)) Naming { n := naming(); f(&n); return n }
	for name, c := range map[string]struct {
		text      string
		key       *ecdsa.PublicKey
		keyID     string
		n         Naming
		now       time.Time
		tolerance time.Duration
	}{
		"another key":            {text, &other.PublicKey, "gw-1", naming(), testTime, 0},
		"no key":                 {text, nil, "gw-1", naming(), testTime, 0},
		"another key's name":     {text, key, "gw-2", naming(), testTime, 0},
		"another type":           {text, key, "gw-1", changed(func(n *Naming) { n.Type = "JWT" }), testTime, 0},
		"another issuer":         {text, key, "gw-1", changed(func(n *Naming) { n.Issuer = "x" }), testTime, 0},
		"another audience":       {text, key, "gw-1", changed(func(n *Naming) { n.Audience = []string{"pin"} }), testTime, 0},
		"another member's value": {text, key, "gw-1", changed(func(n *Naming) { n.Members = map[string]string{"env": "live"} }), testTime, 0},
		"a member not expected":  {text, key, "gw-1", changed(func(n *Naming) { n.Members = nil }), testTime, 0},
		"too late":               {text, key, "gw-1", naming(), testTime.Add(lifetime), time.Hour},
		"too early":              {text, key, "gw-1", naming(), testTime.Add(-2 * time.Second), time.Second},
		"two parts":              {parts[0] + "." + parts[1], key, "gw-1", naming(), testTime, 0},
		"half a signature":       {parts[0] + "." + parts[1] + "." + b64.EncodeToString(sig[:32]), key, "gw-1", naming(), testTime, 0},
		"the high signature":     {parts[0] + "." + parts[1] + "." + b64.EncodeToString(append(sig[:32:32], high.FillBytes(make([]byte, 32))...)), key, "gw-1", naming(), testTime, 0},
		"another payload":        {parts[0] + "." + b64.EncodeToString([]byte("{}")) + "." + parts[2], key, "gw-1", naming(), testTime, 0},
		"too long":               {text + strings.Repeat("A", MaxStatement), key, "gw-1", naming(), testTime, 0},
	} {
		if _, err := Verify(c.text, c.key, c.keyID, c.n, c.now, c.tolerance); !errors.Is(err, ErrStatement) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := Verify(text, key, "gw-1", naming(), testTime.Add(-time.Second), time.Second); err != nil {
		t.Errorf("a clock within the tolerance: %v", err)
	}
	for name, change := range map[string]func(*Claim){
		"no session":      func(c *Claim) { c.Session = "" },
		"no ID":           func(c *Claim) { c.ID = "" },
		"an unknown kind": func(c *Claim) { c.Kind = "pin" },
	} {
		c := claim()
		change(&c)
		if _, err := Verify(signed(t, naming(), c), key, "gw-1", naming(), testTime, 0); !errors.Is(err, ErrStatement) {
			t.Errorf("%s: %v", name, err)
		}
	}
}
