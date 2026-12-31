// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sealed

import (
	"bytes"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"strings"
	"testing"
	"time"
)

var update = flag.Bool("update", false, "write the conformance vectors")

const vectors = "../../../../schema/testdata/ussd/secret-envelope/vectors.json"

// file is what an application tests its side against. HPKE draws a key of its
// own for each envelope, so the file is kept and not written again.
type file struct {
	Comment     string        `json:"comment"`
	Application string        `json:"applicationKey"`
	KeyID       string        `json:"applicationKeyId"`
	Envelopes   []envelopeRow `json:"envelopes"`
	Gateway     string        `json:"gatewayPoint"`
	GatewayID   string        `json:"gatewayKeyId"`
	Naming      Naming        `json:"naming"`
	Now         time.Time     `json:"now"`
	Statements  []statement   `json:"statements"`
}

type envelopeRow struct {
	Name        string `json:"name"`
	Application string `json:"application"`
	Session     string `json:"session"`
	ID          string `json:"id"`
	Nonce       string `json:"nonce"`
	Bound       string `json:"bound"`
	Envelope    string `json:"envelope"`
	Secret      string `json:"secret,omitempty"`
	OK          bool   `json:"ok"`
}

type statement struct {
	Name      string `json:"name"`
	Statement string `json:"statement"`
	Kind      Kind   `json:"kind,omitempty"`
	Session   string `json:"session,omitempty"`
	Hash      string `json:"hash,omitempty"`
	OK        bool   `json:"ok"`
}

func scalar(from byte) []byte {
	out := make([]byte, 32)
	for i := range out {
		out[i] = from + byte(i)
	}
	return out
}

func applicationKey(t testing.TB) *ecdh.PrivateKey {
	t.Helper()
	k, err := ecdh.P256().NewPrivateKey(scalar(0x21))
	if err != nil {
		t.Fatal(err)
	}
	return k
}

func gatewayKey(t testing.TB) *ecdsa.PrivateKey {
	t.Helper()
	k, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), scalar(0x41))
	if err != nil {
		t.Fatal(err)
	}
	return k
}

func binding(s string) Binding {
	return Binding{Application: "com.example.bank", Session: "gws_0123456789abcdefghijkl", ID: "pty_01", Nonce: "non_01", Bound: sha256.Sum256([]byte(s))}
}

func naming() Naming {
	return Naming{Type: DefaultType, Issuer: "gateway-1", Audience: []string{"identity", "pin"}, Members: map[string]string{"env": "test"}}
}

var testTime = time.Date(2026, 12, 31, 12, 0, 0, 123e6, time.UTC)

func write(t *testing.T) {
	t.Helper()
	app, gw := applicationKey(t), gatewayKey(t)
	point, err := gw.PublicKey.Bytes()
	if err != nil {
		t.Fatal(err)
	}
	f := file{
		Comment:     "A secret sealed at the USSD gateway and the gateway's statements (docs/reference/ussd-gateway.md). The keys are counting bytes: never use them. Written by backend/internal/ussd/sealed with -update.",
		Application: hex.EncodeToString(app.Bytes()), KeyID: "app-2026", Gateway: hex.EncodeToString(point), GatewayID: "gw-2026", Naming: naming(), Now: testTime,
	}
	add := func(name, secret string, sealedFor, openedWith Binding, change func(string) string, ok bool) string {
		e, err := Seal([]byte(secret), app.PublicKey(), f.KeyID, sealedFor)
		if err != nil {
			t.Fatal(err)
		}
		raw, err := e.Canonical()
		if err != nil {
			t.Fatal(err)
		}
		text := change(string(raw))
		row := envelopeRow{
			Name: name, Application: openedWith.Application, Session: openedWith.Session, ID: openedWith.ID, Nonce: openedWith.Nonce,
			Bound: hex.EncodeToString(openedWith.Bound[:]), Envelope: text, OK: ok,
		}
		if ok {
			row.Secret = secret
		}
		f.Envelopes = append(f.Envelopes, row)
		return text
	}
	same := func(s string) string { return s }
	first := binding("first")
	envelope := add("four digits", "1234", first, first, same, true)
	add("the longest secret", strings.Repeat("9", MaxSecret), first, first, same, true)
	bare := first
	bare.ID = ""
	add("without an ID", "123456", bare, bare, same, true)
	add("for another content", "1234", first, binding("second"), same, false)
	add("its content exchanged", "1234", first, binding("second"), func(s string) string {
		a, b := first.Bound, binding("second").Bound
		return strings.Replace(s, b64.EncodeToString(a[:]), b64.EncodeToString(b[:]), 1)
	}, false)
	for name, to := range map[string]func(*Binding){
		"another application": func(b *Binding) { b.Application = "com.example.other" },
		"another session":     func(b *Binding) { b.Session = "gws_other0123456789abcdef" },
		"another ID":          func(b *Binding) { b.ID = "pty_02" },
		"another nonce":       func(b *Binding) { b.Nonce = "non_02" },
	} {
		b := first
		to(&b)
		add(name, "1234", first, b, same, false)
	}
	add("a space in the form", "1234", first, first, func(s string) string { return strings.Replace(s, ":", ": ", 1) }, false)

	signer, err := NewSigner(gw, f.GatewayID, f.Naming)
	if err != nil {
		t.Fatal(err)
	}
	other := naming()
	other.Audience = []string{"somebody"}
	stranger, err := NewSigner(gw, f.GatewayID, other)
	if err != nil {
		t.Fatal(err)
	}
	say := func(name string, s *Signer, c Claim, change func(string) string, ok bool) {
		text, err := s.Sign(c)
		if err != nil {
			t.Fatal(err)
		}
		row := statement{Name: name, Statement: change(text), OK: ok}
		if ok {
			row.Kind, row.Session, row.Hash = c.Kind, c.Session, hex.EncodeToString(c.Hash[:])
		}
		f.Statements = append(f.Statements, row)
	}
	start := Claim{Kind: KindStart, Session: first.Session, Hash: sha256.Sum256([]byte("+251911223344")), Network: "63601", ID: "jti-1", At: testTime.Add(-time.Second)}
	secret := Claim{Kind: KindSecret, Session: first.Session, Hash: sha256.Sum256([]byte(envelope)), ID: "jti-2", At: testTime}
	say("somebody dialled +251911223344", signer, start, same, true)
	say("the secret of the first envelope", signer, secret, same, true)
	say("for somebody else", stranger, start, same, false)
	old := start
	old.At = testTime.Add(-lifetime)
	say("too old", signer, old, same, false)
	early := start
	early.At = testTime.Add(time.Minute)
	say("from the future", signer, early, same, false)
	say("a changed letter", signer, start, func(s string) string { return s[:len(s)-8] + "AAAAAAAA" }, false)
	raw, err := json.MarshalIndent(f, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(vectors, append(raw, '\n'), 0o600); err != nil {
		t.Fatal(err)
	}
}

func read(t testing.TB) file {
	t.Helper()
	raw, err := os.ReadFile(vectors)
	if err != nil {
		t.Fatal(err)
	}
	var f file
	if err := json.Unmarshal(raw, &f); err != nil {
		t.Fatal(err)
	}
	return f
}

// Verifies: USSD-021.
func TestVectors_USSD_021(t *testing.T) {
	if *update {
		write(t)
	}
	f := read(t)
	raw, err := hex.DecodeString(f.Application)
	if err != nil {
		t.Fatal(err)
	}
	app, err := ecdh.P256().NewPrivateKey(raw)
	if err != nil {
		t.Fatal(err)
	}
	for _, row := range f.Envelopes {
		b := Binding{Application: row.Application, Session: row.Session, ID: row.ID, Nonce: row.Nonce}
		if _, err := hex.Decode(b.Bound[:], []byte(row.Bound)); err != nil {
			t.Fatal(err)
		}
		var secret []byte
		e, err := Parse([]byte(row.Envelope))
		if err == nil {
			secret, err = Open(e, app, b)
		}
		if (err == nil) != row.OK || string(secret) != row.Secret || err != nil && !errors.Is(err, ErrOpen) {
			t.Errorf("%s: %q, %v", row.Name, secret, err)
		}
	}
	point, err := hex.DecodeString(f.Gateway)
	if err != nil {
		t.Fatal(err)
	}
	gw, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), point)
	if err != nil {
		t.Fatal(err)
	}
	for _, row := range f.Statements {
		c, err := Verify(row.Statement, gw, f.GatewayID, f.Naming, f.Now, time.Second)
		if (err == nil) != row.OK || row.OK && (c.Kind != row.Kind || c.Session != row.Session || hex.EncodeToString(c.Hash[:]) != row.Hash) {
			t.Errorf("%s: %+v, %v", row.Name, c, err)
		}
	}
}

// Verifies: USSD-021, SEC-092.
func TestEnvelopeSaysNothing_SEC_092(t *testing.T) {
	t.Parallel()
	b := binding("x")
	e, err := Seal([]byte("48151623"), applicationKey(t).PublicKey(), "k", b)
	if err != nil {
		t.Fatal(err)
	}
	raw, err := e.Canonical()
	if err != nil {
		t.Fatal(err)
	}
	short, err := Seal([]byte("1"), applicationKey(t).PublicKey(), "k", b)
	if err != nil {
		t.Fatal(err)
	}
	other, err := short.Canonical()
	if err != nil {
		t.Fatal(err)
	}
	if len(raw) != len(other) {
		t.Error("the length of the envelope tells the length of the secret")
	}
	if s := fmt.Sprintf("%v %+v %#v %s", e, e, e, e.LogValue()); strings.Contains(s, "k") || strings.Contains(string(raw), "48151623") {
		t.Errorf("an envelope prints as %q", s)
	}
}

func TestSealRefuses(t *testing.T) {
	t.Parallel()
	key := applicationKey(t).PublicKey()
	for name, b := range map[string]Binding{
		"no content": {Application: "a", Session: "s", Nonce: "n"},
		"no nonce":   {Application: "a", Session: "s", Bound: binding("x").Bound},
		"no session": {Application: "a", Nonce: "n", Bound: binding("x").Bound},
	} {
		if _, err := Seal([]byte("1234"), key, "k", b); err == nil {
			t.Errorf("%s: sealed", name)
		}
	}
	for _, secret := range []string{"", strings.Repeat("1", MaxSecret+1)} {
		if _, err := Seal([]byte(secret), key, "k", binding("x")); err == nil {
			t.Errorf("a secret of %d bytes was sealed", len(secret))
		}
	}
	if _, err := Seal([]byte("1234"), nil, "k", binding("x")); err == nil {
		t.Error("sealed to nobody")
	}
}

func TestSignerRefuses(t *testing.T) {
	t.Parallel()
	key := gatewayKey(t)
	bad := naming()
	bad.Members = map[string]string{"kind": "start"}
	for name, n := range map[string]Naming{"a reserved member": bad, "no audience": {Type: "t", Issuer: "i"}, "nothing": {}} {
		if _, err := NewSigner(key, "k", n); err == nil {
			t.Errorf("%s: taken", name)
		}
	}
	if _, err := NewSigner(nil, "k", naming()); err == nil {
		t.Error("a signer without a key")
	}
}

func FuzzParse(f *testing.F) {
	for _, row := range read(f).Envelopes {
		f.Add([]byte(row.Envelope))
	}
	f.Fuzz(func(t *testing.T, data []byte) {
		e, err := Parse(data)
		if err != nil {
			return
		}
		if again, err := e.Canonical(); err != nil || !bytes.Equal(again, data) {
			t.Error("an envelope has two forms")
		}
	})
}

func FuzzVerify(f *testing.F) {
	for _, row := range read(f).Statements {
		f.Add(row.Statement)
	}
	good := map[string]bool{}
	for _, row := range read(f).Statements {
		good[row.Statement] = row.OK
	}
	key := gatewayKey(f)
	f.Fuzz(func(t *testing.T, s string) {
		if _, err := Verify(s, &key.PublicKey, "gw-2026", naming(), testTime, time.Second); err == nil && !good[s] {
			t.Errorf("a statement nobody signed holds: %q", s)
		}
	})
}
