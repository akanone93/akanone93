// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate

import (
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const marker = "SECRET-IN-REPLY"

func nested(levels int) string {
	return strings.Repeat(`{"a":`, levels-1) + `{}` + strings.Repeat(`}`, levels-1)
}

// Verifies: USSD-020, CHN-021.
func TestDecodeIdentify_CHN_021(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name, reply string
		ok          bool
	}{
		{"a stranger", `{"v":1,"known":false}`, true},
		{"a customer", `{"v":1,"known":true,"userId":"u","user":{"a":null},"consent":"granted","locale":"am"}`, true},
		{"unknown members", `{"v":1,"known":false,"later":{"x":[1]}}`, true},
		{"null stands for absent", `{"v":1,"known":true,"userId":"u","user":null,"consent":null,"locale":null}`, true},
		{"the deepest reply", `{"v":1,"known":false,"x":` + nested(MaxReplyDepth-1) + `}`, true},
		{"too deep", `{"v":1,"known":false,"x":` + nested(MaxReplyDepth) + `}`, false},
		{"the longest user ID", `{"v":1,"known":true,"userId":"` + strings.Repeat("é", 128) + `"}`, true},
		{"a longer one", `{"v":1,"known":true,"userId":"` + strings.Repeat("é", 129) + `"}`, false},
		{"an empty user ID", `{"v":1,"known":true,"userId":""}`, false},
		{"a control character", `{"v":1,"known":true,"userId":"` + marker + `\n"}`, false},
		{"no user ID", `{"v":1,"known":true}`, false},
		{"no version", `{"known":false}`, false},
		{"a later version", `{"v":2,"known":false}`, false},
		{"version zero", `{"v":0,"known":false}`, false},
		{"a version in a string", `{"v":"1","known":false}`, false},
		{"known missing", `{"v":1}`, false},
		{"known of a wrong type", `{"v":1,"known":"` + marker + `"}`, false},
		{"user of a wrong type", `{"v":1,"known":true,"userId":"u","user":["` + marker + `"]}`, false},
		{"another consent", `{"v":1,"known":false,"consent":"` + marker + `"}`, false},
		{"a long locale", `{"v":1,"known":true,"userId":"u","locale":"` + strings.Repeat("a", 36) + `"}`, false},
		{"a member twice", `{"v":1,"known":false,"known":true,"userId":"` + marker + `"}`, false},
		{"another case is another member", `{"v":1,"KNOWN":true,"userId":"u"}`, false},
		{"an array", `["` + marker + `"]`, false},
		{"null", `null`, false},
		{"nothing", ``, false},
		{"no JSON", marker, false},
		{"something behind", `{"v":1,"known":false}` + marker, false},
	} {
		got, err := decodeIdentify([]byte(c.reply))
		expect(t, c.name, c.ok, err)
		if err != nil && (got.Known || got.UserID != "") {
			t.Errorf("%s: something came back with the error", c.name)
		}
	}
}

func expect(t *testing.T, name string, ok bool, err error) {
	t.Helper()
	if ok {
		if err != nil {
			t.Errorf("%s: %v", name, err)
		}
		return
	}
	if code, found := plxerr.CodeOf(err); !found || code != plxerr.AuthDelegateFailed {
		t.Errorf("%s: the error is not AUTH_DELEGATE_FAILED", name)
	} else if strings.Contains(err.Error(), marker) {
		t.Errorf("%s: the error quotes the reply", name)
	}
}

// Verifies: USSD-020.
func TestDecodeVerify_USSD_020(t *testing.T) {
	t.Parallel()
	const accepted = `"v":1,"outcome":"ok","userId":"u"`
	for _, c := range []struct {
		name, reply string
		transaction bool
		ok          bool
		lifetime    time.Duration
	}{
		{"ok", `{` + accepted + `,"token":"a.b","expiresIn":30}`, false, true, 30 * time.Second},
		{"a long lifetime", `{` + accepted + `,"token":"a.b","expiresIn":86400}`, false, true, time.Minute},
		{"an absurd lifetime", `{` + accepted + `,"token":"a.b","expiresIn":9007199254740991}`, false, true, time.Minute},
		{"a token beside a refusal", `{"v":1,"outcome":"wrong","token":"a.b","expiresIn":30,"userId":"u"}`, false, true, 0},
		{"no lifetime", `{` + accepted + `,"token":"a.b"}`, false, false, 0},
		{"a negative lifetime", `{` + accepted + `,"token":"a.b","expiresIn":-1}`, false, false, 0},
		{"a fraction", `{` + accepted + `,"token":"a.b","expiresIn":1.5}`, false, false, 0},
		{"no token", `{` + accepted + `,"expiresIn":30}`, false, false, 0},
		{"a token that breaks a header", `{` + accepted + `,"token":"` + marker + `\r\nX: y","expiresIn":30}`, false, false, 0},
		{"no user ID", `{"v":1,"outcome":"ok","token":"a.b","expiresIn":30}`, false, false, 0},
		{"no outcome", `{"v":1}`, false, false, 0},
		{"an unknown outcome", `{"v":1,"outcome":"` + marker + `"}`, false, false, 0},
		{"another case", `{"v":1,"outcome":"wrong","OUTCOME":"ok"}`, false, true, 0},
		{"negative attempts", `{"v":1,"outcome":"wrong","attemptsLeft":-1}`, false, false, 0},
		{"no time", `{"v":1,"outcome":"locked","unlockAt":"` + marker + `"}`, false, false, 0},
		{"another version", `{"v":2,"outcome":"wrong"}`, false, false, 0},
		{"an approval", `{` + accepted + `,"token":"t","expiresIn":30,"approval":{"signature":"s","keyId":"k","signedAt":"n"}}`, true, true, 30 * time.Second},
		{"half an approval", `{` + accepted + `,"token":"t","expiresIn":30,"approval":{"signature":"s"}}`, true, false, 0},
		{"no approval", `{` + accepted + `,"token":"t","expiresIn":30}`, true, false, 0},
		{"wrong needs no approval", `{"v":1,"outcome":"wrong","attemptsLeft":2}`, true, true, 0},
	} {
		got, err := decodeVerify([]byte(c.reply), c.transaction, time.Minute)
		expect(t, c.name, c.ok, err)
		if got.Lifetime != c.lifetime || (got.Token.Reveal() != "") != (c.lifetime > 0) {
			t.Errorf("%s: lifetime %s, want %s with a token", c.name, got.Lifetime, c.lifetime)
		}
		if (got.Approval != nil) != (c.ok && c.transaction && got.Outcome == OK) {
			t.Errorf("%s: the approval is out of place", c.name)
		}
	}
}

func approve(t *testing.T, key *ecdsa.PrivateKey, challenge string, hash []byte, signedAt string) WireApproval {
	t.Helper()
	digest := sha256.Sum256(ApprovalMessage(challenge, hash, signedAt))
	r, s, err := ecdsa.Sign(rand.Reader, key, digest[:])
	if err != nil {
		t.Fatal(err)
	}
	signature := make([]byte, 2*es256Half)
	r.FillBytes(signature[:es256Half])
	s.FillBytes(signature[es256Half:])
	return WireApproval{Signature: base64.RawURLEncoding.EncodeToString(signature), KeyID: "k", SignedAt: signedAt}
}

// Verifies: USSD-027.
func TestVerifyApproval_USSD_027(t *testing.T) {
	t.Parallel()
	newKey := func(c elliptic.Curve) *ecdsa.PrivateKey {
		key, err := ecdsa.GenerateKey(c, rand.Reader)
		if err != nil {
			t.Fatal(err)
		}
		return key
	}
	key, now := newKey(elliptic.P256()), time.Date(2026, 5, 1, 12, 0, 0, 0, time.UTC)
	hash, other := SummaryHash([]byte(`{"amount":"1"}`)), SummaryHash([]byte(`{"amount":"2"}`))
	at := func(age time.Duration) string { return now.Add(-age).Format(time.RFC3339) }
	good := approve(t, key, "ch-1", hash, at(0))
	redated := good
	redated.SignedAt = at(-time.Second)
	garbled := good
	garbled.Signature = "AAAA"
	for _, c := range []struct {
		name      string
		pub       *ecdsa.PublicKey
		challenge string
		hash      []byte
		approval  WireApproval
		ok        bool
	}{
		{"valid", &key.PublicKey, "ch-1", hash, good, true},
		{"300 seconds old", &key.PublicKey, "ch-1", hash, approve(t, key, "ch-1", hash, at(300*time.Second)), true},
		{"301 seconds old", &key.PublicKey, "ch-1", hash, approve(t, key, "ch-1", hash, at(301*time.Second)), false},
		{"a clock that runs ahead", &key.PublicKey, "ch-1", hash, approve(t, key, "ch-1", hash, at(-time.Minute)), true},
		{"from the future", &key.PublicKey, "ch-1", hash, approve(t, key, "ch-1", hash, at(-2*time.Minute)), false},
		{"another challenge", &key.PublicKey, "ch-2", hash, good, false},
		{"another summary", &key.PublicKey, "ch-1", other, good, false},
		{"another key", &newKey(elliptic.P256()).PublicKey, "ch-1", hash, good, false},
		{"another time than signed", &key.PublicKey, "ch-1", hash, redated, false},
		{"no signature", &key.PublicKey, "ch-1", hash, garbled, false},
		{"no time", &key.PublicKey, "ch-1", hash, approve(t, key, "ch-1", hash, "noon"), false},
		{"no key", nil, "ch-1", hash, good, false},
		{"a key on another curve", &newKey(elliptic.P384()).PublicKey, "ch-1", hash, good, false},
		{"no challenge", &key.PublicKey, "", hash, approve(t, key, "", hash, at(0)), false},
		{"no summary", &key.PublicKey, "ch-1", nil, approve(t, key, "ch-1", nil, at(0)), false},
	} {
		err := verifyApproval(c.pub, c.challenge, c.hash, c.approval, now)
		if c.ok != (err == nil) {
			t.Errorf("%s: got %v", c.name, err)
		}
		if code, _ := plxerr.CodeOf(err); err != nil && code != plxerr.USSDApprovalInvalid {
			t.Errorf("%s: the error is not USSD_APPROVAL_INVALID", c.name)
		}
	}
}

// FuzzReply checks that whatever an institution sends, a decoder returns a value the
// contract allows or the one error, which quotes nothing.
func FuzzReply(f *testing.F) {
	f.Add([]byte(`{"v":1,"known":true,"userId":"u","user":{"a":1},"consent":"granted","locale":"am"}`))
	f.Add([]byte(`{"v":1,"outcome":"ok","userId":"u","token":"a.b","expiresIn":60,"approval":{"signature":"s","keyId":"k","signedAt":"n"}}`))
	f.Add([]byte(`{"v":1,"outcome":"locked","attemptsLeft":0,"unlockAt":"2026-05-01T12:00:00Z"}`))
	f.Add([]byte(nested(MaxReplyDepth + 1)))
	f.Fuzz(func(t *testing.T, reply []byte) {
		identified, err := decodeIdentify(reply)
		if err != nil {
			expect(t, "identify", false, err)
		} else if identified.Known == (identified.UserID == "") {
			t.Error("a customer without an ID, or an ID without a customer")
		}
		for _, transaction := range []bool{false, true} {
			verified, err := decodeVerify(reply, transaction, time.Minute)
			if err != nil {
				expect(t, "verify", false, err)
				continue
			}
			accepted := verified.Outcome == OK
			if !verified.Outcome.known() || accepted != (verified.Token.Reveal() != "") ||
				accepted != (verified.Lifetime > 0) || verified.Lifetime > time.Minute ||
				(verified.Approval != nil) != (accepted && transaction) {
				t.Error("an answer the contract does not allow")
			}
		}
	})
}
