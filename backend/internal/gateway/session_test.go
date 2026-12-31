// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package gateway

import (
	"bytes"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/hpke"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"math/big"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// The form of a signed pass and of a sealed secret (SEC-110, SEC-112,
// ADR-0152), as the application reads them.

type passVector struct {
	Name   string `json:"name"`
	Signed string `json:"signed"`
	Pass   string `json:"pass"`
}

type secretVector struct {
	Name     string            `json:"name"`
	Members  map[string]string `json:"members"`
	Plain    []byte            `json:"plain"`
	Envelope string            `json:"envelope"`
}

type sessionVectors struct {
	Comment          string         `json:"$comment"`
	Label            string         `json:"label"`
	Application      string         `json:"application"`
	Environment      string         `json:"environment"`
	RequestPrivate   []byte         `json:"requestPrivate"`
	RequestPublic    []byte         `json:"requestPublic"`
	Thumbprint       string         `json:"thumbprint"`
	Passes           []passVector   `json:"passes"`
	RefusedPasses    []passVector   `json:"refusedPasses"`
	SecretKey        string         `json:"receiverKey"`
	SecretPrivate    []byte         `json:"receiverPrivate"`
	SecretPublic     []byte         `json:"receiverPublic"`
	EphemeralPrivate []byte         `json:"ephemeralPrivate"`
	Secrets          []secretVector `json:"secrets"`
	RefusedSecrets   []secretVector `json:"refusedSecrets"`
}

var b64url = base64.RawURLEncoding

// canonical writes members as canonical JSON.
func canonical(t *testing.T, m map[string]string) string {
	t.Helper()
	raw, err := json.Marshal(m)
	if err != nil {
		t.Fatal(err)
	}
	out, err := jcs.Canonicalize(raw, 2)
	if err != nil {
		t.Fatal(err)
	}
	return string(out)
}

// thumbprint is the RFC 7638 thumbprint of a P-256 key.
func thumbprint(public []byte) string {
	sum := sha256.Sum256([]byte(`{"crv":"P-256","kty":"EC","x":"` + b64url.EncodeToString(public[1:33]) + `","y":"` + b64url.EncodeToString(public[33:]) + `"}`))
	return b64url.EncodeToString(sum[:])
}

// signPass signs the members of a pass with k.
func signPass(t *testing.T, label string, k *ecdh.PrivateKey, m map[string]string) (signed, pass string) {
	t.Helper()
	signed = canonical(t, m)
	all := map[string]string{
		"sig": b64url.EncodeToString(signLow(t, k, []byte(label+" pass 1\x00"+signed))),
		"key": b64url.EncodeToString(k.PublicKey().Bytes()),
	}
	for name, v := range m {
		all[name] = v
	}
	return signed, canonical(t, all)
}

// passValid is the application's check of a pass's form and signature.
func passValid(t *testing.T, label, pass string) bool {
	t.Helper()
	var m map[string]string
	if json.Unmarshal([]byte(pass), &m) != nil || canonical(t, m) != pass {
		return false
	}
	sig, err1 := b64url.DecodeString(m["sig"])
	key, err2 := b64url.DecodeString(m["key"])
	delete(m, "sig")
	delete(m, "key")
	if err1 != nil || err2 != nil || len(sig) != 64 || !lowS(sig) {
		return false
	}
	public, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), key)
	if err != nil {
		return false
	}
	digest := sha256.Sum256([]byte(label + " pass 1\x00" + canonical(t, m)))
	return ecdsa.Verify(public, digest[:], new(big.Int).SetBytes(sig[:32]), new(big.Int).SetBytes(sig[32:]))
}

// lowS reports whether a signature has the low form of s.
func lowS(sig []byte) bool {
	n := elliptic.P256().Params().N
	return new(big.Int).SetBytes(sig[32:]).Cmp(new(big.Int).Rsh(n, 1)) <= 0
}

// cborText and cborBytes write a string of fewer than 256 bytes (RFC 8949
// §3).
func cborHead(major byte, n int) []byte {
	if n < 24 {
		return []byte{major<<5 | byte(n)} //nolint:gosec // G115: below 24
	}
	return []byte{major<<5 | 24, byte(n)} //nolint:gosec // G115: below 256
}
func cborText(s string) []byte  { return append(cborHead(3, len(s)), s...) }
func cborBytes(b []byte) []byte { return append(cborHead(2, len(b)), b...) }

// secretPlain writes the members of a secret as deterministic CBOR after
// its length, filled to 512 bytes. nonce and sh are bytes, the rest text.
func secretPlain(t *testing.T, m map[string]string) []byte {
	t.Helper()
	names := make([]string, 0, len(m))
	for name := range m {
		names = append(names, name)
	}
	slices.SortFunc(names, func(a, b string) int { return bytes.Compare(cborText(a), cborText(b)) })
	body := cborHead(5, len(m))
	for _, name := range names {
		body = append(body, cborText(name)...)
		if name == "nonce" || name == "sh" {
			raw, err := b64url.DecodeString(m[name])
			if err != nil {
				t.Fatal(err)
			}
			body = append(body, cborBytes(raw)...)
			continue
		}
		body = append(body, cborText(m[name])...)
	}
	out := make([]byte, 512)
	binary.BigEndian.PutUint16(out, uint16(len(body))) //nolint:gosec // G115: below 511
	copy(out[2:], body)
	return out
}

// openSecret opens an envelope as the application does.
func openSecret(t *testing.T, label, application, environment, kid string, key *ecdh.PrivateKey, envelope string) []byte {
	t.Helper()
	var m map[string]string
	if json.Unmarshal([]byte(envelope), &m) != nil || canonical(t, m) != envelope {
		return nil
	}
	enc, err1 := b64url.DecodeString(m["enc"])
	ct, err2 := b64url.DecodeString(m["ct"])
	delete(m, "enc")
	delete(m, "ct")
	want := map[string]string{"cell": application, "env": environment, "kid": kid, "v": "1"}
	if err1 != nil || err2 != nil || canonical(t, m) != canonical(t, want) {
		return nil
	}
	private, err := hpke.NewDHKEMPrivateKey(key)
	if err != nil {
		t.Fatal(err)
	}
	r, err := hpke.NewRecipient(enc, private, hpke.HKDFSHA256(), hpke.AES256GCM(), []byte(label+" pin envelope 1"))
	if err != nil {
		return nil
	}
	plain, err := r.Open([]byte(canonical(t, want)), ct)
	if err != nil {
		return nil
	}
	return plain
}

func makeSessionVectors(t *testing.T) sessionVectors {
	t.Helper()
	request, secret, ephemeral := scalar(t, "request"), scalar(t, "secret"), scalar(t, "secret ephemeral")
	v := sessionVectors{
		Comment: "Signed pass and sealed secret (SEC-110, SEC-112, ADR-0152), written by backend/internal/gateway (go test -run SessionVectors -update-sealed). `signed` is signed after the text `<label> pass 1` and a zero byte. An ES256 signature is random: a maker is checked by its own signature, a reader by these. In `members`, nonce and sh are base64url of bytes.",
		Label:   "example", Application: "app_example", Environment: "test",
		RequestPrivate: request.Bytes(), RequestPublic: request.PublicKey().Bytes(), Thumbprint: thumbprint(request.PublicKey().Bytes()),
		SecretKey: "pin-1", SecretPrivate: secret.Bytes(), SecretPublic: secret.PublicKey().Bytes(), EphemeralPrivate: ephemeral.Bytes(),
	}
	hash := sha256.Sum256([]byte(`{"a":1}`))
	members := map[string]string{
		"op": "example.Send", "bh": b64url.EncodeToString(hash[:]), "iat": "2026-12-31T06:00:00.000Z", "nonce": "AAECAwQFBgcICQoLDA0ODw",
	}
	signed, pass := signPass(t, v.Label, request, members)
	v.Passes = append(v.Passes, passVector{"without a session", signed, pass})
	members["token"] = "opaque.token"
	signed, pass = signPass(t, v.Label, request, members)
	v.Passes = append(v.Passes, passVector{"with a session", signed, pass})

	_, foreign := signPass(t, "other", request, members)
	var m map[string]string
	if err := json.Unmarshal([]byte(pass), &m); err != nil {
		t.Fatal(err)
	}
	sig, _ := b64url.DecodeString(m["sig"])
	high := slices.Clone(sig)
	new(big.Int).Sub(elliptic.P256().Params().N, new(big.Int).SetBytes(sig[32:])).FillBytes(high[32:])
	m["sig"] = b64url.EncodeToString(high)
	v.RefusedPasses = []passVector{
		{Name: "another operation", Pass: strings.Replace(pass, "example.Send", "example.List", 1)},
		{Name: "another token", Pass: strings.Replace(pass, "opaque.token", "opaque.other", 1)},
		{Name: "signed under another label", Pass: foreign},
		{Name: "the high form of s", Pass: canonical(t, m)},
		{Name: "white space", Pass: strings.Replace(pass, ",", ", ", 1)},
	}

	nonce := sha256.Sum256([]byte("one-time number"))
	what := map[string]string{
		"pin": "123456", "purpose": "sign_in", "sh": b64url.EncodeToString(hash[:]), "party": "", "device": v.Thumbprint,
		"nonce": b64url.EncodeToString(nonce[:]), "time": "2026-12-31T06:00:00.000Z",
	}
	bound := map[string]string{"cell": v.Application, "env": v.Environment, "kid": v.SecretKey, "v": "1"}
	plain := secretPlain(t, what)
	enc, ct, err := sealFixed([]byte(v.Label+" pin envelope 1"), []byte(canonical(t, bound)), secret.PublicKey(), ephemeral, plain)
	if err != nil {
		t.Fatal(err)
	}
	envelope := func(change func(m map[string]string)) string {
		m := map[string]string{"enc": b64url.EncodeToString(enc), "ct": b64url.EncodeToString(ct)}
		for name, value := range bound {
			m[name] = value
		}
		change(m)
		return canonical(t, m)
	}
	v.Secrets = []secretVector{{Name: "sign-in", Members: what, Plain: plain, Envelope: envelope(func(map[string]string) {})}}
	v.RefusedSecrets = []secretVector{
		{Name: "another application", Envelope: envelope(func(m map[string]string) { m["cell"] = "app_other" })},
		{Name: "another environment", Envelope: envelope(func(m map[string]string) { m["env"] = "live" })},
		{Name: "another key", Envelope: envelope(func(m map[string]string) { m["kid"] = "pin-2" })},
		{Name: "another version", Envelope: envelope(func(m map[string]string) { m["v"] = "2" })},
		{Name: "a changed byte", Envelope: envelope(func(m map[string]string) { m["ct"] = "A" + strings.TrimPrefix(m["ct"], m["ct"][:1]) })},
	}
	return v
}

// Verifies: SEC-110, SEC-112.
func TestSessionVectors(t *testing.T) {
	t.Parallel()
	path := filepath.FromSlash("../../../schema/testdata/sealed/session.json")
	v := makeSessionVectors(t)
	var got bytes.Buffer
	e := json.NewEncoder(&got)
	e.SetEscapeHTML(false)
	e.SetIndent("", "  ")
	if err := e.Encode(v); err != nil {
		t.Fatal(err)
	}
	if *updateSealed {
		if err := os.WriteFile(path, got.Bytes(), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got.Bytes(), want) {
		t.Error("schema/testdata/sealed/session.json differs from what the code makes; run with -update-sealed")
	}
	for _, p := range v.Passes {
		if !passValid(t, v.Label, p.Pass) {
			t.Errorf("pass %s is refused", p.Name)
		}
	}
	for _, p := range v.RefusedPasses {
		if passValid(t, v.Label, p.Pass) {
			t.Errorf("pass %s is accepted", p.Name)
		}
	}
	key := scalar(t, "secret")
	for _, s := range v.Secrets {
		if plain := openSecret(t, v.Label, v.Application, v.Environment, v.SecretKey, key, s.Envelope); !bytes.Equal(plain, s.Plain) {
			t.Errorf("secret %s does not open", s.Name)
		}
	}
	for _, s := range v.RefusedSecrets {
		if openSecret(t, v.Label, v.Application, v.Environment, v.SecretKey, key, s.Envelope) != nil {
			t.Errorf("secret %s opens", s.Name)
		}
	}
}
