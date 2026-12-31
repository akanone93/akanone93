// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"bytes"
	"crypto"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/hkdf"
	"crypto/hpke"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"math/big"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

var updateSealed = flag.Bool("update-sealed", false, "write schema/testdata/sealed/vectors.json again")

const (
	sealedVersion = 1
	sealedKeyID   = 8
	sealedEnc     = 65
	sealedTag     = 16
)

// field appends a length of 4 bytes and the bytes (ADR-0150).
func field(out, b []byte) []byte {
	return append(binary.BigEndian.AppendUint32(out, uint32(len(b))), b...) //nolint:gosec // G115: a field of a test
}

func boundTo(application, direction string) []byte {
	return append(field(field(nil, []byte(application)), []byte(direction)), sealedVersion)
}

func paddedSize(n int) int {
	for _, step := range []int{256, 1024, 4096, 16384, 65536} {
		if n <= step {
			return step
		}
	}
	return (n + 65535) / 65536 * 65536
}

func pad(b []byte) []byte { return append(b, make([]byte, paddedSize(len(b))-len(b))...) }

func appKeyID(public []byte) []byte {
	sum := sha256.Sum256(public)
	return sum[:sealedKeyID]
}

// application is the receiving side of a sealed call, on the HPKE of the
// standard library: the independent implementation the vectors are held to.
type application struct {
	name, label string
	key         *ecdh.PrivateKey
}

// opened is a call the application has opened, with what seals its answer.
type opened struct {
	fields [][]byte
	export func(context []byte, n int) ([]byte, error)
	name   string
}

func (a application) open(call []byte) (*opened, error) {
	if len(call) <= 1+sealedKeyID+sealedEnc+sealedTag || call[0] != sealedVersion ||
		!bytes.Equal(call[1:1+sealedKeyID], appKeyID(a.key.PublicKey().Bytes())) {
		return nil, errors.New("not a call for this key")
	}
	private, err := hpke.NewDHKEMPrivateKey(a.key)
	if err != nil {
		return nil, err
	}
	rest := call[1+sealedKeyID:]
	r, err := hpke.NewRecipient(rest[:sealedEnc], private, hpke.HKDFSHA256(), hpke.AES256GCM(), []byte(a.label+" sealed call"))
	if err != nil {
		return nil, err
	}
	plain, err := r.Open(boundTo(a.name, "call"), rest[sealedEnc:])
	if err != nil {
		return nil, err
	}
	fields, used, err := readFields(plain, 6)
	if err != nil {
		return nil, err
	}
	if len(plain) != paddedSize(used) || bytes.Trim(plain[used:], "\x00") != nil && len(bytes.Trim(plain[used:], "\x00")) > 0 {
		return nil, errors.New("wrong padding")
	}
	return &opened{fields: fields, name: a.name, export: func(c []byte, n int) ([]byte, error) { return r.Export(string(c), n) }}, nil
}

func readFields(b []byte, n int) (out [][]byte, used int, err error) {
	for range n {
		if len(b)-used < 4 {
			return nil, 0, errors.New("short field")
		}
		size := int(binary.BigEndian.Uint32(b[used:]))
		used += 4
		if size > len(b)-used {
			return nil, 0, errors.New("short field")
		}
		out = append(out, b[used:used+size])
		used += size
	}
	return out, used, nil
}

func (o *opened) seal(context, aad []byte, status byte, content []byte) ([]byte, error) {
	secret, err := o.export(context, 44)
	if err != nil {
		return nil, err
	}
	block, err := aes.NewCipher(secret[:32])
	if err != nil {
		return nil, err
	}
	gcm, err := cipher.NewGCM(block)
	if err != nil {
		return nil, err
	}
	return append([]byte{sealedVersion}, gcm.Seal(nil, secret[32:], pad(field([]byte{status}, content)), aad)...), nil
}

func (o *opened) answer(status byte, content []byte) ([]byte, error) {
	aad := boundTo(o.name, "answer")
	return o.seal(aad, aad, status, content)
}

func (o *opened) message(n uint64, content []byte) ([]byte, error) {
	aad := binary.BigEndian.AppendUint64(boundTo(o.name, "message"), n)
	return o.seal(aad, aad, 0, content)
}

// sealFixed is the sending side with a fixed ephemeral key (RFC 9180 §4.1
// and §5.1), written here only so that the vectors are the same on every
// run.
func sealFixed(info, aad []byte, receiver *ecdh.PublicKey, ephemeral *ecdh.PrivateKey, plain []byte) (enc, sealed []byte, err error) {
	dh, err := ephemeral.ECDH(receiver)
	if err != nil {
		return nil, nil, err
	}
	enc = ephemeral.PublicKey().Bytes()
	kem, suite := []byte("KEM\x00\x10"), []byte("HPKE\x00\x10\x00\x01\x00\x02")
	extract := func(id, salt []byte, name string, ikm []byte) []byte {
		prk, _ := hkdf.Extract(sha256.New, slices.Concat([]byte("HPKE-v1"), id, []byte(name), ikm), salt)
		return prk
	}
	expand := func(id, prk []byte, name string, info []byte, n int) []byte {
		out, _ := hkdf.Expand(sha256.New, prk, string(slices.Concat(binary.BigEndian.AppendUint16(nil, uint16(n)), []byte("HPKE-v1"), id, []byte(name), info)), n) //nolint:gosec // G115: at most 65
		return out
	}
	shared := expand(kem, extract(kem, nil, "eae_prk", dh), "shared_secret", slices.Concat(enc, receiver.Bytes()), 32)
	context := slices.Concat([]byte{0}, extract(suite, nil, "psk_id_hash", nil), extract(suite, nil, "info_hash", info))
	secret := extract(suite, shared, "secret", nil)
	block, err := aes.NewCipher(expand(suite, secret, "key", context, 32))
	if err != nil {
		return nil, nil, err
	}
	gcm, err := cipher.NewGCM(block)
	if err != nil {
		return nil, nil, err
	}
	return enc, gcm.Seal(nil, expand(suite, secret, "base_nonce", context, 12), plain, aad), nil
}

// sealWith seals the fields of a call.
func sealWith(label, name string, receiver *ecdh.PublicKey, ephemeral *ecdh.PrivateKey, inner []byte) ([]byte, error) {
	enc, sealed, err := sealFixed([]byte(label+" sealed call"), boundTo(name, "call"), receiver, ephemeral, pad(inner))
	return slices.Concat([]byte{sealedVersion}, appKeyID(receiver.Bytes()), enc, sealed), err
}

type sealedInner struct {
	Pass       string `json:"pass"`
	Language   string `json:"language"`
	Plugin     string `json:"plugin"`
	Digest     string `json:"digest"`
	AppVersion string `json:"appVersion"`
	Content    string `json:"content"`
}

func (i sealedInner) write() []byte {
	var out []byte
	for _, f := range []string{i.Pass, i.Language, i.Plugin, i.Digest, i.AppVersion, i.Content} {
		out = field(out, []byte(f))
	}
	return out
}

type refusedVector struct {
	Name  string `json:"name"`
	Bytes []byte `json:"bytes"`
}

// statement is a compact JWS taken apart: the text of its header and payload
// and its signature. The compact form is
// base64url(header) "." base64url(payload) "." base64url(signature).
type statement struct {
	Header    string `json:"header"`
	Payload   string `json:"payload"`
	Signature []byte `json:"signature"`
}

type refusedDocument struct {
	Name     string    `json:"name"`
	Reason   string    `json:"reason"`
	Document statement `json:"document"`
}

type sealedVectors struct {
	Comment     string      `json:"$comment"`
	Label       string      `json:"label"`
	Application string      `json:"application"`
	Environment string      `json:"environment"`
	Receiver    string      `json:"receiverPrivate"`
	Public      []byte      `json:"receiverPublic"`
	Ephemeral   string      `json:"ephemeralPrivate"`
	Inner       sealedInner `json:"inner"`
	Direct      []byte      `json:"direct"`
	Call        []byte      `json:"call"`
	Answer      struct {
		Status  int    `json:"status"`
		Content string `json:"content"`
		Bytes   []byte `json:"bytes"`
	} `json:"answer"`
	Refusal  []byte          `json:"refusal"`
	Messages [][]byte        `json:"messages"`
	Refused  []refusedVector `json:"refusedAnswers"`
	Padding  [][2]int        `json:"padding"`
	Document struct {
		Roots    map[string][]byte `json:"roots"`
		Now      int64             `json:"now"`
		Last     int               `json:"lastNumber"`
		Accepted statement         `json:"accepted"`
		KeyID    string            `json:"keyId"`
		Refused  []refusedDocument `json:"refused"`
	} `json:"keyDocument"`
	Releases struct {
		Accepted statement         `json:"accepted"`
		Permits  [2]string         `json:"permits"`
		Refused  []refusedDocument `json:"refused"`
	} `json:"releaseList"`
}

func scalar(t *testing.T, seed string) *ecdh.PrivateKey {
	t.Helper()
	sum := sha256.Sum256([]byte("plux sealed vector " + seed))
	k, err := ecdh.P256().NewPrivateKey(sum[:])
	if err != nil {
		t.Fatal(err)
	}
	return k
}

func signer(t *testing.T, k *ecdh.PrivateKey) *ecdsa.PrivateKey {
	t.Helper()
	s, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), k.Bytes())
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// compactJWS signs as ADR-0150 asks: ES256, the low form of s, and the same
// signature for the same bytes (RFC 6979).
func compactJWS(t *testing.T, k *ecdh.PrivateKey, header map[string]string, payload map[string]any) statement {
	t.Helper()
	enc := base64.RawURLEncoding
	h, err := json.Marshal(header)
	if err != nil {
		t.Fatal(err)
	}
	raw, err := json.Marshal(payload)
	if err != nil {
		t.Fatal(err)
	}
	p, err := jcs.Canonicalize(raw, 8)
	if err != nil {
		t.Fatal(err)
	}
	signed := enc.EncodeToString(h) + "." + enc.EncodeToString(p)
	return statement{Header: string(h), Payload: string(p), Signature: signLow(t, k, []byte(signed))}
}

// signLow is an ES256 signature of 64 bytes in the low form of s, the same
// for the same bytes (RFC 6979).
func signLow(t *testing.T, k *ecdh.PrivateKey, signed []byte) []byte {
	t.Helper()
	digest := sha256.Sum256(signed)
	der, err := signer(t, k).Sign(nil, digest[:], crypto.SHA256)
	if err != nil {
		t.Fatal(err)
	}
	r, s := new(big.Int), new(big.Int)
	rLen := int(der[3])
	r.SetBytes(der[4 : 4+rLen])
	s.SetBytes(der[6+rLen:])
	n := elliptic.P256().Params().N
	if s.Cmp(new(big.Int).Rsh(n, 1)) > 0 {
		s.Sub(n, s)
	}
	out := make([]byte, 64)
	r.FillBytes(out[:32])
	s.FillBytes(out[32:])
	return out
}

func makeSealedVectors(t *testing.T) sealedVectors {
	t.Helper()
	receiver, ephemeral := scalar(t, "receiver"), scalar(t, "ephemeral")
	v := sealedVectors{
		Comment: "Direct and sealed calls (SEC-033, SEC-034, ADR-0150), written by backend/internal/gateway (go test -run SealedVectors -update-sealed). Bytes are base64, private keys hex. A runtime with the given ephemeral key makes exactly `call`; it opens `answer`, `refusal` and `messages` 1, 2 and nothing of `refusedAnswers`. A document is a compact JWS taken apart: the texts of header and payload, and the signature.",
		Label:   "example", Application: "app_example", Environment: "test",
		Receiver: hex.EncodeToString(receiver.Bytes()), Public: receiver.PublicKey().Bytes(), Ephemeral: hex.EncodeToString(ephemeral.Bytes()),
		Inner: sealedInner{ //nolint:gosec // G101: a pass of a test, not a credential
			Pass:     `{"bh":"RBNvo1WzZ4oRRq0W9-hknpT7T8If536DEMBg9hyq_4o","iat":"2026-12-31T06:00:00.000Z","nonce":"AAECAwQFBgcICQoLDA0ODw","op":"example.List"}`,
			Language: "am", Plugin: "home", Digest: strings.Repeat("ab", 32), AppVersion: "1.2.3+45", Content: `{"pageSize":20,"name":"ሰላም"}`,
		},
	}
	v.Direct = v.Inner.write()
	call, err := sealWith(v.Label, v.Application, receiver.PublicKey(), ephemeral, v.Inner.write())
	if err != nil {
		t.Fatal(err)
	}
	v.Call = call
	app := application{name: v.Application, label: v.Label, key: receiver}
	o, err := app.open(call)
	if err != nil {
		t.Fatal(err)
	}
	must := func(b []byte, err error) []byte {
		if err != nil {
			t.Fatal(err)
		}
		return b
	}
	v.Answer.Content = `{"items":[{"name":"ሰላም"}]}`
	v.Answer.Bytes = must(o.answer(0, []byte(v.Answer.Content)))
	v.Refusal = must(o.answer(1, []byte(`{"code":"EX-1"}`)))
	v.Messages = [][]byte{must(o.message(1, []byte(`{"n":1}`))), must(o.message(2, []byte(`{"n":2}`)))}
	other, err := sealWith(v.Label, v.Application, receiver.PublicKey(), scalar(t, "another call"), v.Inner.write())
	if err != nil {
		t.Fatal(err)
	}
	foreign, err := app.open(other)
	if err != nil {
		t.Fatal(err)
	}
	change := func(b []byte, i int) []byte {
		c := bytes.Clone(b)
		c[(i+len(c))%len(c)] ^= 1
		return c
	}
	v.Refused = []refusedVector{
		{"the answer of another call", must(foreign.answer(0, []byte(v.Answer.Content)))},
		{"another version", change(v.Answer.Bytes, 0)},
		{"a changed byte", change(v.Answer.Bytes, 40)},
		{"a changed tag", change(v.Answer.Bytes, -1)},
		{"a cut answer", v.Answer.Bytes[:len(v.Answer.Bytes)-1]},
		{"a stream message in place of the answer", v.Messages[0]},
		{"nothing", []byte{}},
		{"only a version", []byte{1}},
	}
	for _, n := range []int{0, 256, 257, 1024, 1025, 4096, 4097, 16384, 16385, 65536, 65537, 131072, 131073} {
		v.Padding = append(v.Padding, [2]int{n, paddedSize(n)})
	}
	makeDocuments(t, &v, receiver)
	makeReleaseLists(t, &v)
	return v
}

func makeDocuments(t *testing.T, v *sealedVectors, receiver *ecdh.PrivateKey) {
	t.Helper()
	first, second, stranger := scalar(t, "root 1"), scalar(t, "root 2"), scalar(t, "stranger")
	d := &v.Document
	d.Roots = map[string][]byte{"root-1": first.PublicKey().Bytes(), "root-2": second.PublicKey().Bytes()}
	d.Now, d.Last = 1798700000000, 7
	b64 := base64.RawURLEncoding.EncodeToString
	d.KeyID = b64(appKeyID(v.Public))
	entry := "channel " + d.KeyID + " " + b64(v.Public) + " 1798786400000"
	old := scalar(t, "ended").PublicKey().Bytes()
	ended := "channel " + b64(appKeyID(old)) + " " + b64(old) + " 1798699999999"
	make := func(k *ecdh.PrivateKey, header map[string]string, edit func(map[string]any)) statement {
		h := map[string]string{"alg": "ES256", "kid": "root-1", "typ": v.Label + "-keys"}
		for name, value := range header {
			h[name] = value
		}
		p := map[string]any{
			"cell": v.Application, "env": v.Environment, "number": "8", "versions": []string{"1"},
			"methods": []string{"hpke-p256-hkdfsha256-aes256gcm"}, "keys": []string{ended, entry},
		}
		if edit != nil {
			edit(p)
		}
		return compactJWS(t, k, h, p)
	}
	d.Accepted = make(first, nil, nil)
	set := func(name string, value any) func(map[string]any) {
		return func(p map[string]any) { p[name] = value }
	}
	d.Refused = []refusedDocument{
		{"signed by a stranger under the name of a root", "signature", make(stranger, nil, nil)},
		{"signed by one root under the name of the other", "signature", make(first, map[string]string{"kid": "root-2"}, nil)},
		{"another type", "form", make(first, map[string]string{"typ": "other-keys"}, nil)},
		{"another algorithm", "form", make(first, map[string]string{"alg": "none"}, nil)},
		{"another header member", "form", make(first, map[string]string{"jku": "https://example.test"}, nil)},
		{"another application", "application", make(first, nil, set("cell", "app_other"))},
		{"another environment", "application", make(first, nil, set("env", "live"))},
		{"a lower number than the last", "older", make(first, nil, set("number", "6"))},
		{"an unknown version", "weaker", make(first, nil, set("versions", []string{"0", "1"}))},
		{"an unknown method", "weaker", make(first, nil, set("methods", []string{"hpke-p256-hkdfsha256-aes128gcm"}))},
		{"an unknown member", "form", make(first, nil, set("note", "x"))},
		{"a key that is no point of the curve", "form", make(first, nil, set("keys", []string{"channel x " + b64(change0(v.Public)) + " 1798786400000"}))},
		{"no key that has not ended", "ended", make(first, nil, set("keys", []string{ended}))},
	}
	_ = receiver
}

// makeReleaseLists adds the lists of permitted releases (SEC-036), read with
// the roots, the time and the last number of the key document.
func makeReleaseLists(t *testing.T, v *sealedVectors) {
	t.Helper()
	first, stranger := scalar(t, "root 1"), scalar(t, "stranger")
	sum := sha256.Sum256([]byte("a bundle"))
	d := &v.Releases
	d.Permits = [2]string{"home", hex.EncodeToString(sum[:])}
	list := func(k *ecdh.PrivateKey, typ, member string, value any) statement {
		p := map[string]any{
			"cell": v.Application, "env": v.Environment, "number": "8", "end": "1798786400000",
			"releases": []string{d.Permits[0] + " " + d.Permits[1]},
		}
		if member != "" {
			p[member] = value
		}
		return compactJWS(t, k, map[string]string{"alg": "ES256", "kid": "root-1", "typ": v.Label + typ}, p)
	}
	d.Accepted = list(first, "-releases", "", nil)
	d.Refused = []refusedDocument{
		{"signed by a stranger under the name of a root", "signature", list(stranger, "-releases", "", nil)},
		{"a key document in its place", "form", list(first, "-keys", "", nil)},
		{"another application", "application", list(first, "-releases", "cell", "app_other")},
		{"another environment", "application", list(first, "-releases", "env", "live")},
		{"a lower number than the last", "older", list(first, "-releases", "number", "6")},
		{"one that has ended", "ended", list(first, "-releases", "end", "1798700000000")},
		{"an unknown member", "form", list(first, "-releases", "note", "x")},
		{"a release without its hash", "form", list(first, "-releases", "releases", []string{"home"})},
	}
}

func change0(b []byte) []byte {
	c := bytes.Clone(b)
	c[len(c)-1] ^= 1
	return c
}

// TestSealedVectors holds the shared vectors of the sealed call to the HPKE
// of the standard library (SEC-033, SEC-034).
func TestSealedVectors(t *testing.T) {
	t.Parallel()
	path := filepath.FromSlash("../../../schema/testdata/sealed/vectors.json")
	v := makeSealedVectors(t)
	got, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	got = append(got, '\n')
	if *updateSealed {
		if err := os.WriteFile(path, got, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, want) {
		t.Error("schema/testdata/sealed/vectors.json differs from what the code makes; run with -update-sealed")
	}
	o, err := application{name: v.Application, label: v.Label, key: scalar(t, "receiver")}.open(v.Call)
	if err != nil {
		t.Fatal(err)
	}
	for i, want := range []string{v.Inner.Pass, v.Inner.Language, v.Inner.Plugin, v.Inner.Digest, v.Inner.AppVersion, v.Inner.Content} {
		if string(o.fields[i]) != want {
			t.Errorf("field %d = %q, want %q", i, o.fields[i], want)
		}
	}
	for name, app := range map[string]application{
		"another application": {name: "app_other", label: v.Label, key: scalar(t, "receiver")},
		"another label":       {name: v.Application, label: "other", key: scalar(t, "receiver")},
		"another key":         {name: v.Application, label: v.Label, key: scalar(t, "ended")},
	} {
		if _, err := app.open(v.Call); err == nil {
			t.Errorf("%s opens the call", name)
		}
	}
}

// Verifies: SEC-033. The gateway reads the body of a direct or sealed call
// only to hash it, so that the assertion covers it.
func TestCallBodyIsCoveredByTheAssertion(t *testing.T) {
	t.Parallel()
	for typ, want := range map[string]bool{CallContentType: true, "application/json": false, "": false} {
		p := &Pending{req: Request{Header: map[string][]string{"Content-Type": {typ}}}}
		if p.NeedsBody() != want {
			t.Errorf("NeedsBody with %q = %v, want %v", typ, !want, want)
		}
	}
}
