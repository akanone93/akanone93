// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package pinenv

import (
	"bytes"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/hkdf"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

var update = flag.Bool("update", false, "rewrite schema/testdata/ussd/pin-envelope/vectors.json")

const vectorsPath = "../../../../../schema/testdata/ussd/pin-envelope/vectors.json"

// The vectors' keys are counting bytes, so that nobody takes them for real ones.
type vectorFile struct {
	Comment   string   `json:"$comment"`
	Recipient keyPair  `json:"recipient"`
	Vectors   []vector `json:"vectors"`
	Refused   []change `json:"refused"`
}

type keyPair struct {
	KID     string `json:"kid"`
	Private string `json:"private"`
	Public  string `json:"public"`
}

type vector struct {
	Name        string   `json:"name"`
	Secret      string   `json:"secret"`
	App         string   `json:"app"`
	Environment string   `json:"environment"`
	Session     string   `json:"session"`
	SummaryHash string   `json:"summaryHash"`
	Random      string   `json:"random"`
	Info        string   `json:"info"`
	Envelope    Envelope `json:"envelope"`
}

// change is a member of the first vector's binding or envelope that differs, after
// which the envelope must not open.
type change struct {
	Name   string `json:"name"`
	Member string `json:"member"`
	Value  string `json:"value"`
	Of     string `json:"of"`
}

const vectorsComment = "PIN envelope conformance vectors (USSD-021, ADR-0126), written by " +
	"backend/internal/ussd/identity/pinenv (go test -update) and explained in docs/reference/ussd-auth-delegate.md. " +
	"Scalars, points, hashes and the key information are hex; the envelope is as it travels (base64url without padding). " +
	"`random` is the ephemeral private key followed by the IV. Each entry of `refused` changes one member of the " +
	"binding or the envelope of the first vector; the result must not open."

func count(from byte, n int) []byte {
	b := make([]byte, n)
	for i := range b {
		b[i] = from + byte(i)
	}
	return b
}

func testKey(t testing.TB) *ecdh.PrivateKey {
	t.Helper()
	key, err := ecdh.P256().NewPrivateKey(count(0x21, scalarSize))
	if err != nil {
		t.Fatal(err)
	}
	return key
}

func testBinding() Binding {
	b := Binding{App: "com.example.bank", Environment: "production", Session: "s-0001"}
	copy(b.Nonce[:], count(0xa0, NonceSize))
	return b
}

func buildVectors(t *testing.T) vectorFile {
	t.Helper()
	key := testKey(t)
	file := vectorFile{
		Comment: vectorsComment,
		Recipient: keyPair{
			KID: "pin-2026", Private: hex.EncodeToString(key.Bytes()), Public: hex.EncodeToString(key.PublicKey().Bytes()),
		},
	}
	summary := sha256.Sum256([]byte(`{"amount":"250.00","currency":"ETB","payee":"Abebe"}`))
	for i, c := range []struct {
		name, secret string
		hash         []byte
	}{
		{"sign-in", "1234", nil},
		{"transaction", "1234", summary[:]},
		{"longest secret", strings.Repeat("9", MaxSecretBytes), nil},
	} {
		b := testBinding()
		b.Nonce[0] += byte(i)
		b.SummaryHash = c.hash
		random := append(count(byte(0x41+i), scalarSize), count(byte(0x71+i), ivSize)...)
		e, err := Seal([]byte(c.secret), key.PublicKey(), "pin-2026", b, bytes.NewReader(random))
		if err != nil {
			t.Fatal(err)
		}
		file.Vectors = append(file.Vectors, vector{
			Name: c.name, Secret: c.secret, App: b.App, Environment: b.Environment, Session: b.Session,
			SummaryHash: hex.EncodeToString(c.hash), Random: hex.EncodeToString(random),
			Info: hex.EncodeToString(b.info()), Envelope: e,
		})
	}
	file.Refused = []change{
		{"another app", "app", "com.example.shop", "binding"},
		{"another environment", "environment", "staging", "binding"},
		{"another session", "session", "s-0002", "binding"},
		{"another nonce", "nonce", "b0" + hex.EncodeToString(count(0xa1, NonceSize-1)), "binding"},
		{"a transaction nobody confirmed", "summaryHash", hex.EncodeToString(summary[:]), "binding"},
		{"an ephemeral point that is not on the curve", "epk", "04" + strings.Repeat("01", 64), "envelope"},
	}
	return file
}

func unhex(t *testing.T, s string) []byte {
	t.Helper()
	b, err := hex.DecodeString(s)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

// Verifies: USSD-021.
func TestVectors_USSD_021(t *testing.T) {
	t.Parallel()
	built, err := json.MarshalIndent(buildVectors(t), "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	built = append(built, '\n')
	if *update {
		if err := os.WriteFile(filepath.FromSlash(vectorsPath), built, 0o644); err != nil { //nolint:gosec // G306: a committed file
			t.Fatal(err)
		}
	}
	stored, err := os.ReadFile(filepath.FromSlash(vectorsPath))
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(stored, built) {
		t.Fatal("the vectors differ from what Seal makes; run go test -update and review the change")
	}
	var file vectorFile
	if err := json.Unmarshal(stored, &file); err != nil {
		t.Fatal(err)
	}
	key, err := ecdh.P256().NewPrivateKey(unhex(t, file.Recipient.Private))
	if err != nil {
		t.Fatal(err)
	}
	binding := func(v vector) Binding {
		return Binding{
			App: v.App, Environment: v.Environment, Session: v.Session,
			Nonce: v.Envelope.Nonce, SummaryHash: unhex(t, v.SummaryHash),
		}
	}
	for _, v := range file.Vectors {
		secret, err := Open(v.Envelope, key, binding(v))
		if err != nil {
			t.Errorf("%s: %v", v.Name, err)
		} else if string(secret) != v.Secret {
			t.Errorf("%s: another secret came out", v.Name)
		}
	}
	for _, c := range file.Refused {
		e, b := file.Vectors[0].Envelope, binding(file.Vectors[0])
		switch c.Member {
		case "app":
			b.App = c.Value
		case "environment":
			b.Environment = c.Value
		case "session":
			b.Session = c.Value
		case "nonce":
			// Both sides agree on the changed nonce; the key still differs.
			copy(b.Nonce[:], unhex(t, c.Value))
			e.Nonce = b.Nonce
		case "summaryHash":
			b.SummaryHash = unhex(t, c.Value)
		case "epk":
			e.Ephemeral = unhex(t, c.Value)
		default:
			t.Fatalf("%s: unknown member %s", c.Name, c.Member)
		}
		if _, err := Open(e, key, b); !errors.Is(err, ErrOpen) {
			t.Errorf("%s: got %v, want ErrOpen", c.Name, err)
		}
	}
}

// The document's worked example is the first vector, with the steps in between. They
// are derived here from the written construction, not by the code of Seal.
//
// Verifies: USSD-021.
func TestWorkedExample_USSD_021(t *testing.T) {
	t.Parallel()
	document, err := os.ReadFile(filepath.FromSlash("../../../../../docs/reference/ussd-auth-delegate.md"))
	if err != nil {
		t.Fatal(err)
	}
	key, v := testKey(t), buildVectors(t).Vectors[0]
	ephemeral, err := ecdh.P256().NewPublicKey(v.Envelope.Ephemeral)
	if err != nil {
		t.Fatal(err)
	}
	shared, err := key.ECDH(ephemeral)
	if err != nil {
		t.Fatal(err)
	}
	salt := append(ephemeral.Bytes(), key.PublicKey().Bytes()...)
	derived, err := hkdf.Key(sha256.New, shared, salt, string(unhex(t, v.Info)), keySize)
	if err != nil {
		t.Fatal(err)
	}
	block, err := aes.NewCipher(derived)
	if err != nil {
		t.Fatal(err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		t.Fatal(err)
	}
	padded, err := aead.Open(nil, v.Envelope.IV, v.Envelope.Sealed, unhex(t, v.Info))
	if err != nil {
		t.Fatalf("the written construction does not open the envelope: %v", err)
	}
	if !bytes.Equal(padded, append([]byte("\x041234"), make([]byte, paddedSize-5)...)) {
		t.Error("the plaintext is not the padded secret")
	}
	b64 := base64.RawURLEncoding.EncodeToString
	// The document splits the key information into its parts.
	text := strings.ReplaceAll(string(document), "` `", "")
	for name, value := range map[string]string{
		"private key": hex.EncodeToString(key.Bytes()), "info": v.Info,
		"shared secret": hex.EncodeToString(shared), "derived key": hex.EncodeToString(derived),
		"iv": hex.EncodeToString(v.Envelope.IV), "epk": b64(v.Envelope.Ephemeral), "ct": b64(v.Envelope.Sealed),
	} {
		if !strings.Contains(text, value) {
			t.Errorf("the document's example has another %s", name)
		}
	}
}

// Every byte of the envelope counts, and so does the key.
//
// Verifies: USSD-021.
func TestAlteredEnvelope_USSD_021(t *testing.T) {
	t.Parallel()
	key, b := testKey(t), testBinding()
	e, err := Seal([]byte("1234"), key.PublicKey(), "k", b, nil)
	if err != nil {
		t.Fatal(err)
	}
	if secret, err := Open(e, key, b); err != nil || string(secret) != "1234" {
		t.Fatalf("the unaltered envelope does not open: %v", err)
	}
	for name, part := range map[string][]byte{"point": e.Ephemeral, "iv": e.IV, "sealed": e.Sealed, "nonce": e.Nonce[:]} {
		for i := range part {
			part[i] ^= 1
			if _, err := Open(e, key, b); !errors.Is(err, ErrOpen) {
				t.Errorf("%s, byte %d changed: got %v, want ErrOpen", name, i, err)
			}
			part[i] ^= 1
		}
	}
	other, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := Open(e, other, b); !errors.Is(err, ErrOpen) {
		t.Errorf("another institution's key: got %v, want ErrOpen", err)
	}
	for name, size := range map[string]int{"empty": 0, "short": pointSize - 1, "compressed": 33, "infinity": 1} {
		wrong := e
		wrong.Ephemeral = make([]byte, size)
		if size == 33 {
			wrong.Ephemeral = append([]byte{2}, e.Ephemeral[1:33]...)
		}
		if _, err := Open(wrong, key, b); !errors.Is(err, ErrOpen) {
			t.Errorf("%s point: got %v, want ErrOpen", name, err)
		}
	}
}

// Verifies: USSD-021.
func TestPaddingHidesLength_USSD_021(t *testing.T) {
	t.Parallel()
	key, b := testKey(t), testBinding()
	sizes := map[int]bool{}
	for _, n := range []int{1, 4, 6, 12, MaxSecretBytes} {
		e, err := Seal(bytes.Repeat([]byte{'7'}, n), key.PublicKey(), "k", b, nil)
		if err != nil {
			t.Fatal(err)
		}
		text, err := json.Marshal(e)
		if err != nil {
			t.Fatal(err)
		}
		sizes[len(text)] = true
	}
	if len(sizes) != 1 {
		t.Errorf("envelopes of secrets of different lengths have %d sizes, want 1", len(sizes))
	}
}

// An institution that opens an envelope Plux did not pad gets no secret from it.
func TestWrongPadding(t *testing.T) {
	t.Parallel()
	key, b := testKey(t), testBinding()
	good, err := Seal([]byte("1234"), key.PublicKey(), "k", b, nil)
	if err != nil {
		t.Fatal(err)
	}
	ephemeral, err := parsePoint(good.Ephemeral)
	if err != nil {
		t.Fatal(err)
	}
	aead, err := agree(key, ephemeral, good.Ephemeral, key.PublicKey().Bytes(), b.info())
	if err != nil {
		t.Fatal(err)
	}
	for name, change := range map[string]func([]byte){
		"no length":       func(p []byte) { p[0] = 0 },
		"too long":        func(p []byte) { p[0] = paddedSize },
		"not zero behind": func(p []byte) { p[0] = 2; p[paddedSize-1] = 1 },
	} {
		padded := make([]byte, paddedSize)
		change(padded)
		e := good
		e.Sealed = aead.Seal(nil, e.IV, padded, b.info())
		if _, err := Open(e, key, b); !errors.Is(err, ErrOpen) {
			t.Errorf("%s: got %v, want ErrOpen", name, err)
		}
	}
}

func TestSealRefuses(t *testing.T) {
	t.Parallel()
	key, good := testKey(t).PublicKey(), testBinding()
	p384, err := ecdh.P384().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	with := func(change func(*Binding)) Binding {
		b := good
		change(&b)
		return b
	}
	for _, c := range []struct {
		name   string
		secret string
		to     *ecdh.PublicKey
		kid    string
		b      Binding
		random io.Reader
	}{
		{"no secret", "", key, "k", good, nil},
		{"a secret that is too long", strings.Repeat("8", MaxSecretBytes+1), key, "k", good, nil},
		{"no key", "8642", nil, "k", good, nil},
		{"a zero key", "8642", &ecdh.PublicKey{}, "k", good, nil},
		{"a key on another curve", "8642", p384.PublicKey(), "k", good, nil},
		{"no key ID", "8642", key, "", good, nil},
		{"no app", "8642", key, "k", with(func(b *Binding) { b.App = "" }), nil},
		{"no environment", "8642", key, "k", with(func(b *Binding) { b.Environment = "" }), nil},
		{"no session", "8642", key, "k", with(func(b *Binding) { b.Session = "" }), nil},
		{"half a hash", "8642", key, "k", with(func(b *Binding) { b.SummaryHash = make([]byte, 16) }), nil},
		{"no randomness", "8642", key, "k", good, strings.NewReader("")},
		{"randomness for the key alone", "8642", key, "k", good, bytes.NewReader(count(1, scalarSize))},
		{"randomness out of range", "8642", key, "k", good, bytes.NewReader(bytes.Repeat([]byte{0xff}, 1024))},
	} {
		e, err := Seal([]byte(c.secret), c.to, c.kid, c.b, c.random)
		if err == nil {
			t.Errorf("%s: sealed", c.name)
			continue
		}
		if e.Sealed != nil || (len(c.secret) > 1 && strings.Contains(err.Error(), c.secret[:4])) {
			t.Errorf("%s: something of the secret came back", c.name)
		}
	}
	// A draw out of range is drawn again.
	random := append(bytes.Repeat([]byte{0xff}, scalarSize), count(1, scalarSize+ivSize)...)
	if _, err := Seal([]byte("8642"), key, "k", good, bytes.NewReader(random)); err != nil {
		t.Errorf("a second draw: %v", err)
	}
}

func TestOpenRefusesItsOwnMistakes(t *testing.T) {
	t.Parallel()
	key, b := testKey(t), testBinding()
	e, err := Seal([]byte("1234"), key.PublicKey(), "k", b, nil)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := Open(e, nil, b); err == nil {
		t.Error("opened without a key")
	}
	if _, err := Open(e, key, Binding{}); err == nil {
		t.Error("opened without a binding")
	}
}

func TestParseRecipient(t *testing.T) {
	t.Parallel()
	point := testKey(t).PublicKey().Bytes()
	if key, err := ParseRecipient(point); err != nil || !bytes.Equal(key.Bytes(), point) {
		t.Errorf("a good point: %v", err)
	}
	off := bytes.Clone(point)
	off[pointSize-1] ^= 1
	for name, p := range map[string][]byte{
		"nothing": nil, "infinity": {0}, "compressed": append([]byte{2}, point[1:33]...), "off the curve": off,
	} {
		if _, err := ParseRecipient(p); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
}

func TestEnvelopeJSON(t *testing.T) {
	t.Parallel()
	key := testKey(t)
	e, err := Seal([]byte("1234"), key.PublicKey(), "k", testBinding(), nil)
	if err != nil {
		t.Fatal(err)
	}
	text, err := json.Marshal(e)
	if err != nil {
		t.Fatal(err)
	}
	var members map[string]any
	if err := json.Unmarshal(text, &members); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{"v", "kid", "epk", "iv", "ct", "nonce"} {
		if _, ok := members[name]; !ok {
			t.Errorf("member %s is missing", name)
		}
	}
	if len(members) != 6 {
		t.Errorf("got %d members, want 6", len(members))
	}
	// An unknown member is ignored, so that the envelope can grow.
	members["later"] = true
	for name, change := range map[string]func(map[string]any){
		"":                    func(map[string]any) {},
		"no version":          func(m map[string]any) { delete(m, "v") },
		"a later version":     func(m map[string]any) { m["v"] = 2 },
		"no key ID":           func(m map[string]any) { delete(m, "kid") },
		"a wrong type":        func(m map[string]any) { m["ct"] = 5 },
		"a short iv":          func(m map[string]any) { m["iv"] = "AAAA" },
		"padded base64":       func(m map[string]any) { m["nonce"] = "oKGio6SlpqeoqaqrrK2urw==" },
		"no ephemeral key":    func(m map[string]any) { delete(m, "epk") },
		"a too short content": func(m map[string]any) { m["ct"] = "AAAA" },
	} {
		m := map[string]any{}
		for k, v := range members {
			m[k] = v
		}
		change(m)
		altered, err := json.Marshal(m)
		if err != nil {
			t.Fatal(err)
		}
		var read Envelope
		if err := json.Unmarshal(altered, &read); (err == nil) != (name == "") {
			t.Errorf("%q: got %v", name, err)
		}
	}
}

// Verifies: SEC-092.
func TestEnvelopeIsNotPrinted_SEC_092(t *testing.T) {
	t.Parallel()
	e, err := Seal([]byte("1234"), testKey(t).PublicKey(), "key-name", testBinding(), nil)
	if err != nil {
		t.Fatal(err)
	}
	var log bytes.Buffer
	slog.New(slog.NewJSONHandler(&log, nil)).Info("sealed", "pin", e)
	for _, out := range []string{
		fmt.Sprintf("%v", e), fmt.Sprintf("%+v", e), fmt.Sprintf("%#v", e), e.String(),
		fmt.Sprintf("%+v", struct{ PIN Envelope }{e}), log.String(),
	} {
		if !strings.Contains(out, redacted) || strings.Contains(out, "key-name") {
			t.Error("an envelope was printed")
		}
	}
}

// FuzzOpen checks that nothing but the sealed envelope opens, and that nothing
// makes Open fail in another way than by an error.
func FuzzOpen(f *testing.F) {
	key, b := testKey(f), testBinding()
	random := append(count(1, scalarSize), count(9, ivSize)...)
	e, err := Seal([]byte("1234"), key.PublicKey(), "k", b, bytes.NewReader(random))
	if err != nil {
		f.Fatal(err)
	}
	text, err := json.Marshal(e)
	if err != nil {
		f.Fatal(err)
	}
	f.Add(text)
	f.Add(bytes.Replace(text, []byte(`"v":1`), []byte(`"v":2`), 1))
	f.Add([]byte(`{"v":1,"kid":"k","epk":"","iv":"","ct":"","nonce":""}`))
	f.Add([]byte(`null`))
	f.Fuzz(func(t *testing.T, data []byte) {
		var read Envelope
		if json.Unmarshal(data, &read) != nil {
			return
		}
		secret, err := Open(read, key, b)
		if err != nil {
			return
		}
		if string(secret) != "1234" || !bytes.Equal(read.Sealed, e.Sealed) {
			t.Error("a forged envelope opened")
		}
	})
}
