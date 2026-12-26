// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing_test

import (
	"bytes"
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/rand"
	"crypto/x509"
	"encoding/base64"
	"encoding/hex"
	"encoding/pem"
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/pkcs11pb"
	"github.com/nightCode42/plux3/backend/internal/pkcs11wire"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

// Every backend holds a runtime's keys.
var (
	_ signing.RuntimeKeys = (*signing.File)(nil)
	_ signing.RuntimeKeys = (*signing.Vault)(nil)
	_ signing.RuntimeKeys = (*signing.PKCS11)(nil)
)

// Names of the runtime's keys in the tests.
const (
	proofKey     = "plux-runtime-proof"
	agreementKey = "plux-runtime-agreement"
)

// runtimeBackend opens backends over one place of storage, with the given
// names of the two keys, as two instances of one runtime do.
type runtimeBackend struct {
	name string
	open func(t *testing.T, proof, agreement string) signing.RuntimeKeys
	// marksUse says that the storage itself knows what a key is for and
	// refuses the other use with ErrKeyUse.
	marksUse bool
}

// runtimeVault is a Transit engine with both the wrapping key and the
// ecdsa-p256 keys, which the two fakes hold between them.
func runtimeVault(t *testing.T) *httptest.Server {
	t.Helper()
	wrapping, _ := newFakeTransit(t)
	signer, _ := newFakeTokenTransit(t)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if strings.HasSuffix(r.URL.Path, "/plux-secrets") {
			wrapping.ServeHTTP(w, r)
			return
		}
		signer.ServeHTTP(w, r)
	}))
	t.Cleanup(srv.Close)
	return srv
}

// openVault returns a Vault backend with a runtime's keys.
func openVault(t *testing.T, srv *httptest.Server, store signing.Store, proof, agreement string) *signing.Vault {
	t.Helper()
	v, err := signing.NewVault(signing.VaultOptions{
		Address: srv.URL, Token: "s.test-token",
		RuntimeProofKey: proof, RuntimeAgreementKey: agreement, RuntimeStore: store,
	})
	if err != nil {
		t.Fatal(err)
	}
	return v
}

// runtimeBackends are the backends under test, each with fresh storage.
// SoftHSM runs the same checks in cmd/plux-pkcs11-helper.
func runtimeBackends(t *testing.T) []runtimeBackend {
	t.Helper()
	dir := t.TempDir()
	srv, store := runtimeVault(t), signing.KeyFile(filepath.Join(t.TempDir(), "runtime.key"))
	helper := newFakeHelper(t)
	return []runtimeBackend{
		{name: "file", marksUse: true, open: func(t *testing.T, proof, agreement string) signing.RuntimeKeys {
			t.Helper()
			f, err := signing.NewFileWithOptions(signing.FileOptions{Dir: dir, RuntimeProofKey: proof, RuntimeAgreementKey: agreement})
			if err != nil {
				t.Fatal(err)
			}
			return f
		}},
		{name: "vault", open: func(t *testing.T, proof, agreement string) signing.RuntimeKeys {
			t.Helper()
			return openVault(t, srv, store, proof, agreement)
		}},
		{name: "pkcs11", marksUse: true, open: func(t *testing.T, proof, agreement string) signing.RuntimeKeys {
			t.Helper()
			p, err := signing.NewPKCS11(signing.PKCS11Options{
				Socket: helper.path, Timeout: 10 * time.Second, RuntimeProofKey: proof, RuntimeAgreementKey: agreement,
			})
			if err != nil {
				t.Fatal(err)
			}
			return p
		}},
	}
}

// eachRuntimeBackend runs a check over every backend.
func eachRuntimeBackend(t *testing.T, check func(t *testing.T, b runtimeBackend)) {
	t.Helper()
	for _, b := range runtimeBackends(t) {
		t.Run(b.name, func(t *testing.T) {
			t.Parallel()
			check(t, b)
		})
	}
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
func TestRuntimeKeysSignProofs_USSD_032(t *testing.T) {
	t.Parallel()
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		ctx, input := context.Background(), []byte("header.payload")
		sig, id, err := b.open(t, "", "").SignProof(ctx, input)
		if err != nil {
			t.Fatal(err)
		}
		// Another instance of the runtime holds the same keys.
		pub, err := b.open(t, proofKey, agreementKey).PublicKeys(ctx)
		if err != nil {
			t.Fatal(err)
		}
		if id != pub.ProofID || !verifyES256(pub.Proof, input, sig) {
			t.Errorf("the proof does not verify under %s (%s)", pub.ProofID, id)
		}
		if verifyES256(pub.Proof, []byte("header.other"), sig) {
			t.Error("the proof verifies for another input")
		}
		agreement, err := x509.MarshalPKIXPublicKey(pub.Agreement)
		if err != nil {
			t.Fatal(err)
		}
		parsed, err := x509.ParsePKIXPublicKey(agreement)
		if err != nil {
			t.Fatal(err)
		}
		want, err := signing.TokenKeyID(parsed.(*ecdsa.PublicKey))
		if err != nil || pub.AgreementID != want || pub.AgreementID == pub.ProofID {
			t.Errorf("agreement key ID %s, want %s, not %s (%v)", pub.AgreementID, want, pub.ProofID, err)
		}
	})
}

// Verifies: USSD-032.
func TestRuntimeKeysAgreeAsTheOtherSide_USSD_032(t *testing.T) {
	t.Parallel()
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		ctx, keys := context.Background(), b.open(t, "", "")
		pub, err := keys.PublicKeys(ctx)
		if err != nil {
			t.Fatal(err)
		}
		for range 3 {
			peer := newPeer(t)
			got, err := keys.Agree(ctx, peer.PublicKey())
			if err != nil {
				t.Fatal(err)
			}
			want, err := peer.ECDH(pub.Agreement)
			if err != nil {
				t.Fatal(err)
			}
			if len(got) != signing.RuntimeSecretSize || !bytes.Equal(got, want) {
				t.Error("the two sides do not agree")
			}
		}
	})
}

// Verifies: USSD-032.
func TestRuntimeKeysRefuseABadPeer_USSD_032(t *testing.T) {
	t.Parallel()
	other := func(c ecdh.Curve) *ecdh.PublicKey {
		k, err := c.GenerateKey(rand.Reader)
		if err != nil {
			t.Fatal(err)
		}
		return k.PublicKey()
	}
	peers := map[string]*ecdh.PublicKey{
		"none": nil, "no point": {}, "P-384": other(ecdh.P384()), "X25519": other(ecdh.X25519()),
	}
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		keys := b.open(t, "", "")
		for name, peer := range peers {
			if secret, err := keys.Agree(context.Background(), peer); !errors.Is(err, signing.ErrPeerKey) || secret != nil {
				t.Errorf("%s: %v, want ErrPeerKey", name, err)
			}
		}
	})
}

// With the two names swapped in a configuration, the agreement key never
// signs and the proof key never agrees.
//
// Verifies: USSD-032.
func TestRuntimeKeysHaveOneUse_USSD_032(t *testing.T) {
	t.Parallel()
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		ctx := context.Background()
		pub, err := b.open(t, proofKey, agreementKey).PublicKeys(ctx)
		if err != nil {
			t.Fatal(err)
		}
		swapped := b.open(t, agreementKey, proofKey)
		_, id, signErr := swapped.SignProof(ctx, []byte("header.payload"))
		if id == pub.AgreementID {
			t.Error("the agreement key signed")
		}
		secret, agreeErr := swapped.Agree(ctx, newPeer(t).PublicKey())
		if agreeErr == nil || secret != nil {
			t.Error("the proof key agreed on a secret")
		}
		if b.marksUse && (!errors.Is(signErr, signing.ErrKeyUse) || !errors.Is(agreeErr, signing.ErrKeyUse)) {
			t.Errorf("sign: %v, agree: %v, want ErrKeyUse", signErr, agreeErr)
		}
	})
}

// Instances that start at once end up with one pair of keys.
//
// Verifies: USSD-032.
func TestRuntimeKeysAreSharedByInstances_USSD_032(t *testing.T) {
	t.Parallel()
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		ctx := context.Background()
		instances := []signing.RuntimeKeys{b.open(t, "", ""), b.open(t, "", ""), b.open(t, "", "")}
		peer := newPeer(t)
		var wg sync.WaitGroup
		secrets := make([][]byte, 4*len(instances))
		ids := make([]string, len(secrets))
		for i := range secrets {
			wg.Go(func() {
				keys := instances[i%len(instances)]
				var err error
				if secrets[i], err = keys.Agree(ctx, peer.PublicKey()); err != nil {
					t.Errorf("Agree: %v", err)
				}
				if _, ids[i], err = keys.SignProof(ctx, []byte("header.payload")); err != nil {
					t.Errorf("SignProof: %v", err)
				}
			})
		}
		wg.Wait()
		for i := range secrets {
			if !bytes.Equal(secrets[i], secrets[0]) || ids[i] != ids[0] {
				t.Fatal("two instances hold different keys")
			}
		}
	})
}

// A content key wrapped for the runtime opens with the secret the backend
// agrees on, and only as a runtime's.
//
// Verifies: USSD-033, SEC-053.
func TestRuntimeKeysOpenTheirContentKeys_USSD_033(t *testing.T) {
	t.Parallel()
	contentKey := bytes.Repeat([]byte{0x5a}, bundle.ContentKeySize)
	eachRuntimeBackend(t, func(t *testing.T, b runtimeBackend) {
		ctx, keys := context.Background(), signing.RuntimeOnly(b.open(t, "", ""))
		pub, err := keys.PublicKeys(ctx)
		if err != nil {
			t.Fatal(err)
		}
		runtime := bundle.RuntimeKeyInfo("id-1", "app-1", "production", 7)
		device := bundle.KeyInfo("id-1", "app-1", "production", 7)
		open := func(wrappedWith, openedWith []byte) ([]byte, error) {
			w, err := bundle.WrapContentKey(contentKey, pub.Agreement, wrappedWith, nil)
			if err != nil {
				t.Fatal(err)
			}
			peer, err := ecdh.P256().NewPublicKey(w.EphemeralPublicKey)
			if err != nil {
				t.Fatal(err)
			}
			secret, err := keys.Agree(ctx, peer)
			if err != nil {
				t.Fatal(err)
			}
			return bundle.UnwrapWithSecret(w, pub.Agreement, secret, openedWith)
		}
		if got, err := open(runtime, runtime); err != nil || !bytes.Equal(got, contentKey) {
			t.Errorf("the runtime's content key does not open: %v", err)
		}
		if _, err := open(device, runtime); err == nil {
			t.Error("a device's content key opened as a runtime's")
		}
		if _, err := open(runtime, device); err == nil {
			t.Error("a runtime's content key opened as a device's")
		}
	})
}

// Verifies: USSD-032.
func TestRuntimeOnlyHidesTheBackend_USSD_032(t *testing.T) {
	t.Parallel()
	narrow := signing.RuntimeOnly(backend(t))
	if _, ok := narrow.(signing.Signer); ok {
		t.Error("a Signer is reachable through RuntimeOnly")
	}
	if _, ok := narrow.(signing.TokenSigner); ok {
		t.Error("a TokenSigner is reachable through RuntimeOnly")
	}
	if _, ok := narrow.(signing.Crypter); ok {
		t.Error("a Crypter is reachable through RuntimeOnly")
	}
	if _, _, err := narrow.SignProof(context.Background(), []byte("header.payload")); err != nil {
		t.Errorf("SignProof through RuntimeOnly: %v", err)
	}
}

// The file backend stores standard PKCS#8 only the owner can read, and is
// no more allowed in production than before.
//
// Verifies: USSD-032.
func TestFileRuntimeKeysOnDisk_USSD_032(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	f, err := signing.NewFile(dir)
	if err != nil {
		t.Fatal(err)
	}
	if f.AllowedInProduction() {
		t.Error("the file backend allows production")
	}
	if _, err := f.PublicKeys(context.Background()); err != nil {
		t.Fatal(err)
	}
	entries, err := os.ReadDir(dir)
	if err != nil || len(entries) != 2 {
		t.Fatalf("%d files, %v; want the two keys", len(entries), err)
	}
	for _, name := range []string{proofKey + ".proof.pem", agreementKey + ".agreement.pem"} {
		path := filepath.Join(dir, name)
		info, err := os.Stat(path)
		if err != nil {
			t.Fatal(err)
		}
		if info.Mode().Perm() != 0o600 {
			t.Errorf("%s has mode %o, want 600", name, info.Mode().Perm())
		}
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		block, _ := pem.Decode(data)
		if block == nil || block.Type != "PRIVATE KEY" {
			t.Fatalf("%s is not a PKCS#8 PEM file", name)
		}
		if _, err := x509.ParsePKCS8PrivateKey(block.Bytes); err != nil {
			t.Errorf("%s does not parse", name)
		}
	}
}

// Verifies: USSD-032.
func TestFileRuntimeKeyThatIsDamaged_USSD_032(t *testing.T) {
	t.Parallel()
	good := newP256(t)
	for name, content := range map[string][]byte{
		"half a key": pemOf(good.der[:len(good.der)/2]), "no PEM": []byte("not a key"), "empty": {},
	} {
		dir := t.TempDir()
		if err := os.WriteFile(filepath.Join(dir, agreementKey+".agreement.pem"), content, 0o600); err != nil {
			t.Fatal(err)
		}
		f, err := signing.NewFile(dir)
		if err != nil {
			t.Fatal(err)
		}
		_, err = f.Agree(context.Background(), newPeer(t).PublicKey())
		if err == nil {
			t.Errorf("%s: accepted", name)
		}
		noSecret(t, err, good.secrets())
	}
}

// The wrapped key is only ever this runtime's agreement key: a damaged one,
// and another secret under the same Transit key, are refused.
//
// Verifies: USSD-032.
func TestVaultRuntimeKeyThatIsNotOurs_USSD_032(t *testing.T) {
	t.Parallel()
	ctx, srv, peer := context.Background(), runtimeVault(t), newPeer(t)
	good := signing.KeyFile(filepath.Join(t.TempDir(), "runtime.key"))
	v := openVault(t, srv, good, "", "")
	want, err := v.Agree(ctx, peer.PublicKey())
	if err != nil {
		t.Fatal(err)
	}
	wrapped, err := good.Load(ctx)
	if err != nil {
		t.Fatal(err)
	}
	scalar := bytes.Repeat([]byte{0x41}, 32)
	secret, err := signing.Seal(ctx, v, scalar, []byte("environment-secret:e:k"))
	if err != nil {
		t.Fatal(err)
	}
	short, err := signing.Seal(ctx, v, scalar[:31], []byte("runtime-agreement-key:"+agreementKey))
	if err != nil {
		t.Fatal(err)
	}
	altered := bytes.Clone(wrapped)
	altered[len(altered)-1] ^= 1
	for name, stored := range map[string][]byte{
		"another secret": secret.Encode(), "a short scalar": short.Encode(),
		"altered": altered, "cut": wrapped[:20], "empty": nil,
	} {
		got, err := openVault(t, srv, signing.KeyValue(stored), "", "").Agree(ctx, peer.PublicKey())
		if err == nil || got != nil {
			t.Errorf("%s: accepted", name)
		}
		noSecret(t, err, []string{string(scalar), hex.EncodeToString(scalar), base64.StdEncoding.EncodeToString(scalar)})
	}
	// The same bytes given as a value are the same key.
	got, err := openVault(t, srv, signing.KeyValue(wrapped), "", "").Agree(ctx, peer.PublicKey())
	if err != nil || !bytes.Equal(got, want) {
		t.Errorf("the key given as a value differs: %v", err)
	}
	if _, err := openVault(t, srv, nil, "", "").Agree(ctx, peer.PublicKey()); err == nil {
		t.Error("agreed without a store")
	}
}

// Verifies: USSD-032.
func TestRuntimeStoresNeverReplaceAKey_USSD_032(t *testing.T) {
	t.Parallel()
	ctx, path := context.Background(), filepath.Join(t.TempDir(), "runtime.key")
	file := signing.KeyFile(path)
	if _, err := file.Load(ctx); !errors.Is(err, signing.ErrNoKey) {
		t.Errorf("Load of nothing: %v, want ErrNoKey", err)
	}
	if err := file.Save(ctx, []byte("first")); err != nil {
		t.Fatal(err)
	}
	for name, store := range map[string]signing.Store{"file": file, "value": signing.KeyValue([]byte("first"))} {
		if err := store.Save(ctx, []byte("second")); !errors.Is(err, signing.ErrKeyExists) {
			t.Errorf("%s: a second Save: %v, want ErrKeyExists", name, err)
		}
		if got, err := store.Load(ctx); err != nil || string(got) != "first" {
			t.Errorf("%s: Load = %q, %v", name, got, err)
		}
	}
	if info, err := os.Stat(path); err != nil || info.Mode().Perm() != 0o600 {
		t.Errorf("the key file: %v, %v; want mode 600", info, err)
	}
	if left, err := os.ReadDir(filepath.Dir(path)); err != nil || len(left) != 1 {
		t.Errorf("%d files beside the key, %v", len(left)-1, err)
	}
}

// Verifies: USSD-032.
func TestPKCS11RuntimeDistrustsTheHelper_USSD_032(t *testing.T) {
	t.Parallel()
	secret := bytes.Repeat([]byte{0x42}, 31)
	derived := func(b []byte) *pkcs11pb.Response {
		return &pkcs11pb.Response{Response: &pkcs11pb.Response_Derive{Derive: &pkcs11pb.DeriveResponse{Secret: b}}}
	}
	for name, tc := range map[string]struct {
		answer *pkcs11pb.Response
		want   error
	}{
		"a helper of an older release": {&pkcs11pb.Response{Response: &pkcs11pb.Response_Error{Error: &pkcs11pb.Error{
			Code: pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST, Message: pkcs11wire.UnknownOperation,
		}}}, signing.ErrHelperTooOld},
		"no key":            {helperError(pkcs11pb.ErrorCode_ERROR_CODE_KEY_NOT_FOUND), signing.ErrNoKey},
		"a short secret":    {derived(secret), nil},
		"no secret":         {derived(nil), nil},
		"another operation": {&pkcs11pb.Response{Response: &pkcs11pb.Response_Sign{Sign: &pkcs11pb.SignResponse{}}}, nil},
	} {
		f := newFakeHelper(t)
		f.override = func(*pkcs11pb.Request) *pkcs11pb.Response { return tc.answer }
		got, err := newPKCS11(t, f).Agree(context.Background(), newPeer(t).PublicKey())
		if err == nil || got != nil || (tc.want != nil && !errors.Is(err, tc.want)) {
			t.Errorf("%s: %v, want %v", name, err, tc.want)
		}
		noSecret(t, err, []string{string(secret), hex.EncodeToString(secret)})
	}
}

// A key the operator replaced on the token is reported at the next call.
//
// Verifies: USSD-032.
func TestPKCS11RuntimeSeesAReplacedKey_USSD_032(t *testing.T) {
	t.Parallel()
	ctx, f := context.Background(), newFakeHelper(t)
	p := newPKCS11(t, f)
	before, err := p.PublicKeys(ctx)
	if err != nil {
		t.Fatal(err)
	}
	replacement := newP256(t).key
	f.mu.Lock()
	f.keys[agreementKey] = replacement
	f.mu.Unlock()
	after, err := p.PublicKeys(ctx)
	if err != nil || after.AgreementID == before.AgreementID || after.ProofID != before.ProofID {
		t.Errorf("agreement %s then %s, %v", before.AgreementID, after.AgreementID, err)
	}
}

// Verifies: USSD-032.
func TestRuntimeKeyNames_USSD_032(t *testing.T) {
	t.Parallel()
	open := map[string]func(proof, agreement string) error{
		"file": func(p, a string) error {
			_, err := signing.NewFileWithOptions(signing.FileOptions{Dir: t.TempDir(), RuntimeProofKey: p, RuntimeAgreementKey: a})
			return err
		},
		"vault": func(p, a string) error {
			_, err := signing.NewVault(signing.VaultOptions{Address: "https://vault", Token: "t", RuntimeProofKey: p, RuntimeAgreementKey: a})
			return err
		},
		"pkcs11": func(p, a string) error {
			_, err := signing.NewPKCS11(signing.PKCS11Options{Socket: "/s", RuntimeProofKey: p, RuntimeAgreementKey: a})
			return err
		},
	}
	for name, open := range open {
		if err := open("proof-1", "agree-1"); err != nil {
			t.Errorf("%s: %v", name, err)
		}
		for _, bad := range [][2]string{{"same", "same"}, {"../proof", ""}, {"", "Agree"}} {
			if err := open(bad[0], bad[1]); err == nil {
				t.Errorf("%s: accepted %q", name, bad)
			}
		}
		if name == "file" {
			continue // its keys differ in the file name, whatever they are called
		}
		for _, taken := range []string{"plux-secrets", "plux-tokens-production", "plux-tokens-development"} {
			if err := open(taken, ""); err == nil {
				t.Errorf("%s: the proof key shares %s", name, taken)
			}
			if err := open("", taken); err == nil {
				t.Errorf("%s: the agreement key shares %s", name, taken)
			}
		}
	}
}
