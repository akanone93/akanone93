// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimeproof_test

import (
	"bytes"
	"context"
	"crypto"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"math/big"
	"net/url"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

const (
	runtimeID = "0190b6d4-5e2f-7c3a-9b1d-2f4e6a8c0d1e"
	procedure = "/plux.internal.runtime.v1.RuntimeSyncService/GetManifest"
)

// now is on a whole second, as an issued-at claim is.
var now = time.Date(2026, 12, 23, 12, 0, 0, 0, time.UTC)

// newKeys returns the keys of a runtime with the file backend.
func newKeys(t testing.TB) (signing.RuntimeKeys, signing.RuntimePublicKeys) {
	t.Helper()
	f, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	public, err := f.PublicKeys(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	return signing.RuntimeOnly(f), public
}

// certificate returns a client certificate with a workload identity.
func certificate(t testing.TB, uris, names []string) *x509.Certificate {
	t.Helper()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "ussd"},
		NotBefore: now.Add(-time.Hour), NotAfter: now.Add(time.Hour), DNSNames: names,
	}
	for _, raw := range uris {
		uri, err := url.Parse(raw)
		if err != nil {
			t.Fatal(err)
		}
		template.URIs = append(template.URIs, uri)
	}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	return cert
}

// b64 encodes a segment.
func b64(b []byte) string { return base64.RawURLEncoding.EncodeToString(b) }

// forge signs a header and a payload written by hand with the runtime's key.
func forge(t testing.TB, keys signing.RuntimeKeys, header, payload string) string {
	t.Helper()
	input := b64([]byte(header)) + "." + b64([]byte(payload))
	signature, _, err := keys.SignProof(context.Background(), []byte(input))
	if err != nil {
		t.Fatal(err)
	}
	return input + "." + b64(signature)
}

// segments decodes the header and the payload of a statement.
func segments(t testing.TB, token string) (header, payload string) {
	t.Helper()
	parts := strings.Split(token, ".")
	out := make([]string, 2)
	for i := range out {
		b, err := base64.RawURLEncoding.DecodeString(parts[i])
		if err != nil {
			t.Fatal(err)
		}
		out[i] = string(b)
	}
	return out[0], out[1]
}

// swap replaces the only occurrence of a text, so that a case of a table
// cannot pass because it changed nothing.
func swap(t testing.TB, in, old, with string) string {
	t.Helper()
	if strings.Count(in, old) != 1 {
		t.Fatalf("the statement holds %q %d times, want once", old, strings.Count(in, old))
	}
	return strings.Replace(in, old, with, 1)
}

// Verifies: USSD-031.
// A request carries the public keys, the certificate's fingerprint and names
// and the backend, and nothing private.
func TestEnrolment_RoundTrip_USSD_031(t *testing.T) {
	t.Parallel()
	keys, public := newKeys(t)
	cert := certificate(t, []string{"spiffe://bank.example/ussd?a=1&b=2"}, []string{"USSD.bank.example", "ussd.bank.example"})
	request, err := runtimeproof.NewEnrolment(context.Background(), keys, cert, runtimeproof.BackendVault, now)
	if err != nil {
		t.Fatal(err)
	}
	got, err := runtimeproof.ParseEnrolment(request)
	if err != nil {
		t.Fatal(err)
	}
	if !got.Proof.Equal(public.Proof) || !got.Agreement.Equal(public.Agreement) {
		t.Error("the request does not carry the runtime's public keys")
	}
	if got.Certificate != runtimeproof.Fingerprint(cert) || got.Backend != "vault" || !got.IssuedAt.Equal(now) {
		t.Errorf("the request = backend %q at %s", got.Backend, got.IssuedAt)
	}
	if want := []string{"spiffe://bank.example/ussd?a=1&b=2", "ussd.bank.example"}; !slices.Equal(got.IDs, want) {
		t.Errorf("the identities = %q, want %q", got.IDs, want)
	}
	_, payload := segments(t, request)
	header, _ := segments(t, request)
	if strings.Contains(header+payload, `"d"`) {
		t.Error("the request holds a private key")
	}
}

// Verifies: USSD-031.
// A DNS name that reads as a URI is no workload identity.
func TestIdentities_USSD_031(t *testing.T) {
	t.Parallel()
	got := runtimeproof.Identities(&x509.Certificate{DNSNames: []string{"spiffe://bank.example/ussd", "b.example", "", "A.example", "a.example"}})
	if want := []string{"a.example", "b.example"}; !slices.Equal(got, want) {
		t.Errorf("identities = %q, want %q", got, want)
	}
	if got := runtimeproof.Identities(&x509.Certificate{}); got == nil || len(got) != 0 {
		t.Errorf("a certificate without names has %q, want an empty list", got)
	}
}

// Verifies: USSD-031.
// A request that was altered, or that says something this package never
// writes, is refused, also when the holder of the key signed it.
func TestParseEnrolment_Refuses_USSD_031(t *testing.T) {
	t.Parallel()
	keys, _ := newKeys(t)
	_, other := newKeys(t)
	cert := certificate(t, []string{"spiffe://bank.example/ussd"}, nil)
	request, err := runtimeproof.NewEnrolment(context.Background(), keys, cert, runtimeproof.BackendFile, now)
	if err != nil {
		t.Fatal(err)
	}
	header, payload := segments(t, request)
	fingerprint := runtimeproof.Fingerprint(cert)
	certs := hex.EncodeToString(fingerprint[:])
	jwkOf := header[strings.Index(header, `{"crv"`) : len(header)-1]
	agreement := payload[strings.Index(payload, `{"crv"`) : strings.Index(payload, `},"certs"`)+1]
	point, err := runtimeproof.Point(other.Proof)
	if err != nil {
		t.Fatal(err)
	}
	foreign, err := json.Marshal(map[string]string{"crv": "P-256", "kty": "EC", "x": b64(point[1:33]), "y": b64(point[33:])})
	if err != nil {
		t.Fatal(err)
	}
	signed := func(h, p string) string { return forge(t, keys, h, p) }
	parts := strings.Split(request, ".")
	cases := map[string]string{
		"empty":                    "",
		"two parts":                parts[0] + "." + parts[1],
		"a payload of another key": parts[0] + "." + b64([]byte(swap(t, payload, `"file"`, `"pkcs11"`))) + "." + parts[2],
		"a header of another key":  b64([]byte(swap(t, header, jwkOf, string(foreign)))) + "." + parts[1] + "." + parts[2],
		"no signature":             parts[0] + "." + parts[1] + ".",
		"a short signature":        parts[0] + "." + parts[1] + "." + b64(make([]byte, 63)),
		"a zero signature":         parts[0] + "." + parts[1] + "." + b64(make([]byte, 64)),
		"padding":                  request + "=",
		"a line break":             parts[0] + "." + parts[1] + ".\n" + parts[2],
		"too long":                 strings.Repeat("A", 20_000),
		"alg none":                 signed(swap(t, header, "ES256", "none"), payload),
		"alg HS256":                signed(swap(t, header, "ES256", "HS256"), payload),
		"the type of a proof":      signed(swap(t, header, "plux-runtime-enrolment+jwt", "plux-runtime-proof+jwt"), payload),
		"the type of DPoP":         signed(swap(t, header, "plux-runtime-enrolment+jwt", "dpop+jwt"), payload),
		"P-384":                    signed(swap(t, header, "P-256", "P-384"), payload),
		"another key type":         signed(swap(t, header, `"EC"`, `"OKP"`), payload),
		"a point off the curve":    signed(swap(t, header, jwkOf, `{"crv":"P-256","kty":"EC","x":"`+b64(make([]byte, 32))+`","y":"`+b64(make([]byte, 32))+`"}`), payload),
		"a header field more":      signed(swap(t, header, `{"typ"`, `{"kid":"x","typ"`), payload),
		"a repeated header field":  signed(swap(t, header, `"alg":"ES256"`, `"alg":"none","alg":"ES256"`), payload),
		"another case":             signed(swap(t, header, `"alg"`, `"ALG"`), payload),
		"a private key":            signed(swap(t, header, `{"crv"`, `{"d":"AA","crv"`), payload),
		"one key for both uses":    signed(header, swap(t, payload, agreement, jwkOf)),
		"no agreement key":         signed(header, swap(t, payload, `"agreement":`+agreement+`,`, ``)),
		"a claim more":             signed(header, swap(t, payload, `{"agreement"`, `{"admin":true,"agreement"`)),
		"a short fingerprint":      signed(header, swap(t, payload, certs, certs[2:])),
		"an upper-case hash":       signed(header, swap(t, payload, certs, strings.ToUpper(certs[:62])+"AF")),
		"no fingerprint":           signed(header, swap(t, payload, certs, "")),
		"an unknown backend":       signed(header, swap(t, payload, `"file"`, `"kms"`)),
		"no backend":               signed(header, swap(t, payload, `"file"`, `""`)),
		"no identities":            signed(header, swap(t, payload, `["spiffe://bank.example/ussd"]`, `null`)),
		"an empty identity":        signed(header, swap(t, payload, `["spiffe://bank.example/ussd"]`, `[""]`)),
		"no time":                  signed(header, swap(t, payload, `"iat":1798027200`, `"iat":0`)),
		"a time beyond time":       signed(header, swap(t, payload, `"iat":1798027200`, `"iat":9000000000000000000`)),
		"a fraction":               signed(header, swap(t, payload, `"iat":1798027200`, `"iat":1798027200.5`)),
		"space":                    signed(header, payload+" "),
	}
	if _, err := runtimeproof.ParseEnrolment(signed(header, payload)); err != nil {
		t.Fatalf("the statement the cases start from: %v", err)
	}
	for name, token := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			_, err := runtimeproof.ParseEnrolment(token)
			if code, ok := plxerr.CodeOf(err); !ok || code != plxerr.InvalidFormat {
				t.Fatalf("%v, want %s", err, plxerr.InvalidFormat)
			}
			if strings.Contains(err.Error(), certs) || strings.Contains(err.Error(), "bank.example") {
				t.Error("the refusal repeats the request")
			}
		})
	}
}

// Verifies: USSD-031.
// A request is not made without a certificate or for a backend that holds no
// runtime keys.
func TestNewEnrolment_Refuses_USSD_031(t *testing.T) {
	t.Parallel()
	keys, _ := newKeys(t)
	ctx := context.Background()
	if _, err := runtimeproof.NewEnrolment(ctx, keys, nil, runtimeproof.BackendFile, now); err == nil {
		t.Error("a request without a certificate was made")
	}
	if _, err := runtimeproof.NewEnrolment(ctx, keys, certificate(t, nil, nil), "memory", now); err == nil {
		t.Error("a request for an unknown backend was made")
	}
	if _, err := runtimeproof.NewEnrolment(ctx, replaced{keys}, certificate(t, nil, nil), runtimeproof.BackendFile, now); err == nil {
		t.Error("a request signed with another key than it names was made")
	}
	many := make([]string, 400)
	for i := range many {
		many[i] = "spiffe://bank.example/" + strings.Repeat("w", 20+i%7) + string(rune('a'+i%26))
	}
	if _, err := runtimeproof.NewEnrolment(ctx, keys, certificate(t, many, nil), runtimeproof.BackendFile, now); err == nil {
		t.Error("a request nobody could read was made")
	}
}

// replaced is a backend whose proof key changes between reading and signing.
type replaced struct{ signing.RuntimeKeys }

// SignProof signs and names another key.
func (r replaced) SignProof(ctx context.Context, input []byte) ([]byte, string, error) {
	signature, _, err := r.RuntimeKeys.SignProof(ctx, input)
	return signature, "another", err //nolint:wrapcheck // a test
}

// newProof returns a proof for the expected call.
func newProof(t testing.TB, keys signing.RuntimeKeys, session string) string {
	t.Helper()
	proof, err := runtimeproof.NewProof(context.Background(), keys, runtimeproof.Claims{RuntimeID: runtimeID, Procedure: procedure, Session: session}, now)
	if err != nil {
		t.Fatal(err)
	}
	return proof
}

// expect is the call the tests make.
var expect = runtimeproof.Expect{RuntimeID: runtimeID, Procedure: procedure}

// wantRefusal checks that a failure is the one text and names its check.
func wantRefusal(t *testing.T, err error, check string) {
	t.Helper()
	var r *runtimeproof.Refusal
	if !errors.As(err, &r) {
		t.Fatalf("%v, want a refusal", err)
	}
	if r.Error() != "runtimeproof: the proof is not valid" {
		t.Errorf("the refusal reads %q", r.Error())
	}
	if r.Check() != check {
		t.Errorf("the check is %q, want %q", r.Check(), check)
	}
}

// Verifies: USSD-031.
// A proof verifies for its call, names its key and has an identifier of its
// own.
func TestProof_RoundTrip_USSD_031(t *testing.T) {
	t.Parallel()
	keys, public := newKeys(t)
	first, second := newProof(t, keys, ""), newProof(t, keys, "session-1")
	a, err := runtimeproof.Verify(first, public.Proof, expect, now)
	if err != nil {
		t.Fatal(err)
	}
	b, err := runtimeproof.Verify(second, public.Proof, expect, now)
	if err != nil {
		t.Fatal(err)
	}
	if a.RuntimeID != runtimeID || a.Procedure != procedure || a.Session != "" || !a.IssuedAt.Equal(now) || b.Session != "session-1" {
		t.Errorf("the claims = %+v and %+v", a, b)
	}
	if a.ID == "" || a.ID == b.ID {
		t.Error("two proofs share an identifier")
	}
	kid, err := runtimeproof.KeyID(first)
	if err != nil {
		t.Fatal(err)
	}
	request, err := runtimeproof.NewEnrolment(context.Background(), keys, certificate(t, nil, nil), runtimeproof.BackendFile, now)
	if err != nil {
		t.Fatal(err)
	}
	enrolled, err := runtimeproof.ParseEnrolment(request)
	if err != nil || enrolled.Thumbprint != kid {
		t.Errorf("the enrolled key is %q and the proof names %q, %v", enrolled.Thumbprint, kid, err)
	}
}

// Verifies: USSD-031.
// The clock may be a minute off in either direction, and no more.
func TestVerify_Clock_USSD_031(t *testing.T) {
	t.Parallel()
	keys, public := newKeys(t)
	proof := newProof(t, keys, "")
	for _, tc := range []struct {
		name string
		at   time.Duration
		ok   bool
	}{
		{"a minute late", runtimeproof.Window, true},
		{"more than a minute late", runtimeproof.Window + time.Nanosecond, false},
		{"a minute early", -runtimeproof.Window, true},
		{"more than a minute early", -runtimeproof.Window - time.Nanosecond, false},
		{"a year late", 365 * 24 * time.Hour, false},
	} {
		_, err := runtimeproof.Verify(proof, public.Proof, expect, now.Add(tc.at))
		if tc.ok && err != nil {
			t.Errorf("%s: %v", tc.name, err)
		}
		if !tc.ok {
			wantRefusal(t, err, "time")
		}
	}
}

// Verifies: USSD-031.
// A proof for another call, of another key or type, or altered in any field is
// refused with one text.
func TestVerify_Refuses_USSD_031(t *testing.T) {
	t.Parallel()
	keys, public := newKeys(t)
	_, other := newKeys(t)
	proof := newProof(t, keys, "session-1")
	header, payload := segments(t, proof)
	parts := strings.Split(proof, ".")
	signed := func(h, p string) string { return forge(t, keys, h, p) }
	altered := func(old, with string) string {
		return parts[0] + "." + b64([]byte(swap(t, payload, old, with))) + "." + parts[2]
	}
	jti := payload[strings.Index(payload, `"jti":"`)+7:][:22]
	p384, err := ecdsa.GenerateKey(elliptic.P384(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name, proof string
		key         *ecdsa.PublicKey
		expect      runtimeproof.Expect
		check       string
	}{
		{"empty", "", public.Proof, expect, "format"},
		{"not a JWS", "a.b", public.Proof, expect, "format"},
		{"too long", proof + strings.Repeat("A", 20_000), public.Proof, expect, "format"},
		{"an altered runtime", altered(runtimeID, runtimeID[:35]+"f"), public.Proof, expect, "signature"},
		{"an altered procedure", altered("GetManifest", "GetChannelKeys"), public.Proof, expect, "signature"},
		{"an altered time", altered("1798027200", "1798027201"), public.Proof, expect, "signature"},
		{"an altered identifier", altered(jti, b64(make([]byte, 16))), public.Proof, expect, "signature"},
		{"an altered session", altered("session-1", "session-2"), public.Proof, expect, "signature"},
		{"no signature", parts[0] + "." + parts[1] + "." + b64(make([]byte, 64)), public.Proof, expect, "signature"},
		{"another key", proof, other.Proof, expect, "key"},
		{"a key of P-384", proof, &p384.PublicKey, expect, "key"},
		{"no key", proof, nil, expect, "key"},
		{"another runtime", proof, public.Proof, runtimeproof.Expect{RuntimeID: "another", Procedure: procedure}, "runtime"},
		{"no expected runtime", signed(header, swap(t, payload, runtimeID, "")), public.Proof, runtimeproof.Expect{Procedure: procedure}, "runtime"},
		{"another procedure", proof, public.Proof, runtimeproof.Expect{RuntimeID: runtimeID, Procedure: "/x/Y"}, "procedure"},
		{"no expected procedure", signed(header, swap(t, payload, procedure, "")), public.Proof, runtimeproof.Expect{RuntimeID: runtimeID}, "procedure"},
		{"alg none", signed(swap(t, header, "ES256", "none"), payload), public.Proof, expect, "algorithm"},
		{"alg ES384", signed(swap(t, header, "ES256", "ES384"), payload), public.Proof, expect, "algorithm"},
		{"the type of an enrolment", signed(swap(t, header, "plux-runtime-proof+jwt", "plux-runtime-enrolment+jwt"), payload), public.Proof, expect, "type"},
		{"the type of DPoP", signed(swap(t, header, "plux-runtime-proof+jwt", "dpop+jwt"), payload), public.Proof, expect, "type"},
		{"a header field more", signed(swap(t, header, `{"typ"`, `{"jwk":{},"typ"`), payload), public.Proof, expect, "header"},
		{"a repeated claim", signed(header, swap(t, payload, `{"rid"`, `{"rid":"x","rid"`)), public.Proof, expect, "claims"},
		{"a claim more", signed(header, swap(t, payload, `{"rid"`, `{"exp":1,"rid"`)), public.Proof, expect, "claims"},
		{"a missing claim", signed(header, swap(t, payload, `"iat":1798027200,`, ``)), public.Proof, expect, "claims"},
		{"a short identifier", signed(header, swap(t, payload, jti, "AAAA")), public.Proof, expect, "identifier"},
		{"no identifier", signed(header, swap(t, payload, jti, "")), public.Proof, expect, "identifier"},
		{"a negative time", signed(header, swap(t, payload, "1798027200", "-1")), public.Proof, expect, "time"},
		{"a time beyond time", signed(header, swap(t, payload, "1798027200", "9000000000000000000")), public.Proof, expect, "time"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			_, err := runtimeproof.Verify(tc.proof, tc.key, tc.expect, now)
			wantRefusal(t, err, tc.check)
		})
	}
	if _, err := runtimeproof.Verify(signed(header, payload), public.Proof, expect, now); err != nil {
		t.Fatalf("the statement the cases start from: %v", err)
	}
}

// A proof that covers a body is refused for another body, for a call that does
// not look at the body, and the reverse: a proof without the claim is refused
// where the body must be covered.
//
// Verifies: USSD-022.
func TestVerify_Body_USSD_022(t *testing.T) {
	t.Parallel()
	keys, public := newKeys(t)
	body, other := sha256.Sum256([]byte("a message")), sha256.Sum256([]byte("another message"))
	prove := func(hash []byte) string {
		proof, err := runtimeproof.NewProof(t.Context(), keys, runtimeproof.Claims{RuntimeID: runtimeID, Procedure: procedure, Session: "s", BodyHash: hash}, now)
		if err != nil {
			t.Fatal(err)
		}
		return proof
	}
	for _, tc := range []struct {
		name         string
		proven, sent []byte
		refused      bool
	}{
		{"the body it covers", body[:], body[:], false},
		{"no body on either side", nil, nil, false},
		{"another body", body[:], other[:], true},
		{"a proof that covers none", nil, body[:], true},
		{"a call that checks none", body[:], nil, true},
	} {
		e := expect
		e.BodyHash = tc.sent
		c, err := runtimeproof.Verify(prove(tc.proven), public.Proof, e, now)
		if tc.refused {
			wantRefusal(t, err, "body")
			continue
		}
		if err != nil || !bytes.Equal(c.BodyHash, tc.sent) {
			t.Errorf("%s: %v, %v", tc.name, c, err)
		}
	}
	if _, err := runtimeproof.NewProof(t.Context(), keys, runtimeproof.Claims{RuntimeID: runtimeID, Procedure: procedure, BodyHash: []byte("short")}, now); err == nil {
		t.Error("a hash that is no SHA-256 was signed")
	}
}

// Verifies: USSD-031.
// A signature in the form of X.509 is not one of JOSE.
func TestVerify_DERSignature_USSD_031(t *testing.T) {
	t.Parallel()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	keys, public := newKeys(t)
	parts := strings.Split(newProof(t, keys, ""), ".")
	digest := crypto.SHA256.New()
	digest.Write([]byte(parts[0] + "." + parts[1]))
	der, err := key.Sign(rand.Reader, digest.Sum(nil), crypto.SHA256)
	if err != nil {
		t.Fatal(err)
	}
	_, err = runtimeproof.Verify(parts[0]+"."+parts[1]+"."+b64(der), public.Proof, expect, now)
	wantRefusal(t, err, "signature")
}

// FuzzParseEnrolment feeds the parser anything: it never panics, and what it
// accepts can be stored.
func FuzzParseEnrolment(f *testing.F) {
	keys, _ := newKeys(f)
	request, err := runtimeproof.NewEnrolment(context.Background(), keys, certificate(f, []string{"spiffe://bank.example/ussd"}, nil), runtimeproof.BackendFile, now)
	if err != nil {
		f.Fatal(err)
	}
	header, payload := segments(f, request)
	f.Add(request)
	f.Add(forge(f, keys, header, payload+" "))
	f.Add("..")
	f.Fuzz(func(t *testing.T, token string) {
		got, err := runtimeproof.ParseEnrolment(token)
		if err != nil {
			return
		}
		point, err := runtimeproof.Point(got.Proof)
		if err != nil || len(point) != 65 || got.Agreement == nil || got.Thumbprint == "" || slices.Contains(got.IDs, "") {
			t.Errorf("an accepted request cannot be stored: %v", err)
		}
	})
}

// FuzzVerify feeds the verifier anything: it never panics, and accepts nothing
// but the proof of the call.
func FuzzVerify(f *testing.F) {
	keys, public := newKeys(f)
	proof := newProof(f, keys, "")
	header, payload := segments(f, proof)
	f.Add(proof)
	f.Add(forge(f, keys, header, payload+" "))
	f.Add("..")
	f.Fuzz(func(t *testing.T, token string) {
		claims, err := runtimeproof.Verify(token, public.Proof, expect, now)
		if err == nil && (claims.RuntimeID != runtimeID || claims.Procedure != procedure || claims.ID == "") {
			t.Errorf("a proof of another call was accepted: %+v", claims)
		}
		var r *runtimeproof.Refusal
		if err != nil && !errors.As(err, &r) {
			t.Errorf("a failure is not a refusal: %v", err)
		}
	})
}
