// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package pkcs11helper

import (
	"bytes"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"log/slog"
	"strings"
	"testing"

	"google.golang.org/protobuf/encoding/protowire"

	"github.com/nightCode42/plux3/backend/internal/pkcs11pb"
	"github.com/nightCode42/plux3/backend/internal/pkcs11wire"
)

// newAgreementToken is a fake token that also holds the P-256 key "agree",
// with the identifier 5, and the options that name it an agreement key.
func newAgreementToken(t *testing.T) (*fakeToken, *ecdsa.PrivateKey, Options) {
	t.Helper()
	token := newFakeToken(t)
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	token.keys["agree"] = fakeKey{ec: key, id: []byte{5}}
	signer := token.keys["token"]
	signer.id = []byte{6}
	token.keys["token"] = signer
	return token, key, Options{AgreementKeys: []string{"agree", "release", "absent"}}
}

// deriveOnce asks a helper for a secret.
func deriveOnce(t *testing.T, path, ref string, peer []byte) *pkcs11pb.Response {
	t.Helper()
	return roundTrip(t, path, frameOf(t, &pkcs11pb.Request{Request: &pkcs11pb.Request_Derive{
		Derive: &pkcs11pb.DeriveRequest{KeyRef: ref, PeerPublicKey: peer},
	}}))
}

// newPeer returns the other side of an exchange.
func newPeer(t *testing.T) *ecdh.PrivateKey {
	t.Helper()
	k, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	return k
}

// Verifies: USSD-032.
func TestServerDerives_USSD_032(t *testing.T) {
	t.Parallel()
	token, key, opts := newAgreementToken(t)
	path, peer := serveFake(t, token, opts), newPeer(t)
	pub, err := key.PublicKey.ECDH()
	if err != nil {
		t.Fatal(err)
	}
	want, err := peer.ECDH(pub)
	if err != nil {
		t.Fatal(err)
	}
	for _, ref := range []string{"pkcs11:object=agree", "pkcs11:id=%05", "pkcs11:object=agree;id=%05"} {
		resp := deriveOnce(t, path, ref, peer.PublicKey().Bytes())
		if !bytes.Equal(resp.GetDerive().GetSecret(), want) {
			t.Errorf("%s: %v; the two sides do not agree", ref, errorCode(resp))
		}
	}
}

// A bad point never reaches the token.
//
// Verifies: USSD-032.
func TestServerRefusesABadPoint_USSD_032(t *testing.T) {
	t.Parallel()
	token, _, opts := newAgreementToken(t)
	path, good := serveFake(t, token, opts), newPeer(t).PublicKey().Bytes()
	offCurve := bytes.Clone(good)
	offCurve[64] ^= 1
	p384, err := ecdh.P384().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	for name, point := range map[string][]byte{
		"none": nil, "infinity": {0}, "infinity padded": make([]byte, 65), "off the curve": offCurve,
		"zero coordinates": append([]byte{4}, make([]byte, 64)...), "short": good[:64], "long": append(bytes.Clone(good), 0),
		"compressed": append([]byte{2 + good[64]&1}, good[1:33]...), "P-384": p384.PublicKey().Bytes(),
	} {
		if got := errorCode(deriveOnce(t, path, "pkcs11:object=agree", point)); got != pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST {
			t.Errorf("%s: %v, want INVALID_REQUEST", name, got)
		}
	}
	if token.derived != 0 {
		t.Errorf("the token was asked %d times", token.derived)
	}
}

// Verifies: USSD-032.
func TestServerKeepsKeysToOneUse_USSD_032(t *testing.T) {
	t.Parallel()
	token, _, opts := newAgreementToken(t)
	path, unlisted := serveFake(t, token, opts), serveFake(t, token, Options{})
	peer := newPeer(t).PublicKey().Bytes()
	const refused = pkcs11pb.ErrorCode_ERROR_CODE_KEY_USE_REFUSED
	sign := func(path, ref string) *pkcs11pb.Response {
		return roundTrip(t, path, frameOf(t, signRequest(ref, pkcs11pb.Algorithm_ALGORITHM_ECDSA_P256_SHA256, make([]byte, 32))))
	}
	for name, resp := range map[string]*pkcs11pb.Response{
		"signing with an agreement key":       sign(path, "pkcs11:object=agree"),
		"signing with it by its identifier":   sign(path, "pkcs11:id=%05"),
		"deriving with a signing key":         deriveOnce(t, path, "pkcs11:object=token", peer),
		"deriving with it by its identifier":  deriveOnce(t, path, "pkcs11:id=%06", peer),
		"deriving when no key is listed":      deriveOnce(t, unlisted, "pkcs11:object=agree", peer),
		"deriving with a key that is unknown": deriveOnce(t, path, "pkcs11:object=other", peer),
	} {
		if got := errorCode(resp); got != refused {
			t.Errorf("%s: %v, want %v", name, got, refused)
		}
	}
	if token.derived != 0 || token.signed != 0 {
		t.Errorf("the token derived %d times and signed %d times", token.derived, token.signed)
	}
	// A key that signs still does, by its identifier too.
	if sig := sign(path, "pkcs11:id=%06").GetSign().GetSignature(); len(sig) != signatureSize {
		t.Errorf("a signature of %d bytes", len(sig))
	}
}

// Verifies: USSD-032.
func TestServerDeriveFailures_USSD_032(t *testing.T) {
	t.Parallel()
	peer := newPeer(t)
	for name, tc := range map[string]struct {
		ref  string
		with func(*fakeToken)
		want pkcs11pb.ErrorCode
	}{
		"bad reference":  {"object=agree", nil, pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST},
		"no such key":    {"pkcs11:object=absent", nil, pkcs11pb.ErrorCode_ERROR_CODE_KEY_NOT_FOUND},
		"no such id":     {"pkcs11:id=%09", nil, pkcs11pb.ErrorCode_ERROR_CODE_KEY_NOT_FOUND},
		"an Ed25519 key": {"pkcs11:object=release", nil, pkcs11pb.ErrorCode_ERROR_CODE_UNSUPPORTED_ALGORITHM},
		"no CKA_DERIVE": {"pkcs11:object=agree", func(f *fakeToken) {
			key := f.keys["agree"]
			key.noDerive = true
			f.keys["agree"] = key
		}, pkcs11pb.ErrorCode_ERROR_CODE_KEY_USE_REFUSED},
		"a short secret": {"pkcs11:object=agree", func(f *fakeToken) { f.badLength = true }, pkcs11pb.ErrorCode_ERROR_CODE_INTERNAL},
		"token detail":   {"pkcs11:object=agree", func(f *fakeToken) { f.deriveErr = errors.New("CKR_PIN 1234") }, pkcs11pb.ErrorCode_ERROR_CODE_INTERNAL},
	} {
		token, key, opts := newAgreementToken(t)
		if tc.with != nil {
			tc.with(token)
		}
		var logged bytes.Buffer
		opts.Log = slog.New(slog.NewTextHandler(&logged, nil))
		resp := NewServer(token, opts).Respond(t.Context(), &pkcs11pb.Request{Request: &pkcs11pb.Request_Derive{
			Derive: &pkcs11pb.DeriveRequest{KeyRef: tc.ref, PeerPublicKey: peer.PublicKey().Bytes()},
		}})
		if got := errorCode(resp); got != tc.want {
			t.Errorf("%s: %v, want %v", name, got, tc.want)
		}
		pub, err := key.PublicKey.ECDH()
		if err != nil {
			t.Fatal(err)
		}
		secret, err := peer.ECDH(pub)
		if err != nil {
			t.Fatal(err)
		}
		said := resp.GetError().GetMessage() + logged.String()
		if strings.Contains(resp.GetError().GetMessage(), "1234") || strings.Contains(said, hex.EncodeToString(secret[1:])) {
			t.Errorf("%s: the answer or the log says too much", name)
		}
	}
}

// A request of a later release is told apart from a refusal, which is what
// a server's error for an outdated helper relies on.
//
// Verifies: USSD-032.
func TestServerNamesAnUnknownOperation_USSD_032(t *testing.T) {
	t.Parallel()
	var later pkcs11pb.Request
	later.ProtoReflect().SetUnknown(protowire.AppendBytes(protowire.AppendTag(nil, 99, protowire.BytesType), []byte("later")))
	resp := roundTrip(t, serveFake(t, newFakeToken(t), Options{}), frameOf(t, &later)).GetError()
	if resp.GetCode() != pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST || resp.GetMessage() != pkcs11wire.UnknownOperation {
		t.Errorf("%v %q", resp.GetCode(), resp.GetMessage())
	}
}
