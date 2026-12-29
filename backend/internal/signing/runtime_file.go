// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing

import (
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/x509"
	"encoding/pem"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
)

// SignProof signs a proof's signing input with the proof key, creating the
// key on first use.
func (f *File) SignProof(_ context.Context, signingInput []byte) ([]byte, string, error) {
	key, err := f.runtimeKey(runtimeProof)
	if err != nil {
		return nil, "", err
	}
	return signES256(key, signingInput)
}

// PublicKeys returns the public halves of the runtime's keys.
func (f *File) PublicKeys(_ context.Context) (RuntimePublicKeys, error) {
	proof, err := f.runtimeKey(runtimeProof)
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	agreement, err := f.agreementKey()
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	return newRuntimePublicKeys(&proof.PublicKey, agreement.PublicKey())
}

// Agree returns the secret of the agreement key and a peer's key.
func (f *File) Agree(_ context.Context, peer *ecdh.PublicKey) ([]byte, error) {
	if _, err := peerPoint(peer); err != nil {
		return nil, err
	}
	key, err := f.agreementKey()
	if err != nil {
		return nil, err
	}
	return agree(key, peer)
}

// agreementKey returns the agreement key in the form that agrees.
func (f *File) agreementKey() (*ecdh.PrivateKey, error) {
	key, err := f.runtimeKey(runtimeAgreement)
	if err != nil {
		return nil, err
	}
	agreement, err := key.ECDH()
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s does not agree on keys", f.runtime.agreement)
	}
	return agreement, nil
}

// runtimeKey returns the key of a use, generating it on first use. The use
// is part of the file's name, and a name that holds the other kind of key
// is refused: swapped names in a configuration never make one key do both.
func (f *File) runtimeKey(use runtimeUse) (*ecdsa.PrivateKey, error) {
	name, other := f.runtime.proof, runtimeAgreement
	if use == runtimeAgreement {
		name, other = f.runtime.agreement, runtimeProof
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if key, ok := f.runtimeKeys[use]; ok {
		return key, nil
	}
	path := func(u runtimeUse) string { return filepath.Join(f.dir, name+"."+string(u)+".pem") }
	if _, err := os.Lstat(path(other)); err == nil {
		return nil, fmt.Errorf("%w: %s is the runtime's %s key", ErrKeyUse, name, other)
	}
	data, err := os.ReadFile(path(use)) //nolint:gosec // the name is checked against keyRef
	if errors.Is(err, fs.ErrNotExist) {
		data, err = createRuntimeKey(path(use))
	}
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s: %w", name, err)
	}
	defer clear(data)
	key, err := parseRuntimeKey(data)
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s: %w", name, err)
	}
	f.runtimeKeys[use] = key
	return key, nil
}

// createRuntimeKey generates a P-256 key and stores it. When another
// process stored one first, that one is returned.
func createRuntimeKey(path string) ([]byte, error) {
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return nil, fmt.Errorf("generate: %w", err)
	}
	der, err := x509.MarshalPKCS8PrivateKey(key)
	if err != nil {
		return nil, fmt.Errorf("encode: %w", err)
	}
	defer clear(der)
	data := pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: der})
	err = createKeyFile(path, data)
	if err == nil {
		return data, nil
	}
	clear(data)
	if errors.Is(err, ErrKeyExists) {
		return os.ReadFile(path) //nolint:gosec,wrapcheck // the caller checked the name and names the key
	}
	return nil, err
}

// parseRuntimeKey reads a PKCS#8 P-256 key. The parser's error is dropped:
// it must not describe the key.
func parseRuntimeKey(data []byte) (*ecdsa.PrivateKey, error) {
	invalid := errors.New("the file is not a PKCS#8 P-256 private key")
	der, err := privateKeyDER(data)
	if err != nil {
		return nil, invalid
	}
	defer clear(der)
	key, err := parseP256(der)
	if err != nil {
		return nil, invalid
	}
	return key, nil
}
