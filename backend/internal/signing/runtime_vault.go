// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing

import (
	"context"
	"crypto/ecdh"
	"crypto/rand"
	"errors"
	"fmt"
)

// SignProof signs a proof's signing input with the proof key, a Transit
// key created, not exportable, on first use.
func (v *Vault) SignProof(ctx context.Context, signingInput []byte) ([]byte, string, error) {
	return v.signES256(ctx, v.runtime.proof, signingInput)
}

// PublicKeys returns the public halves of the runtime's keys. A proof key
// that was rotated in Vault is listed with its latest version, the one that
// signs.
func (v *Vault) PublicKeys(ctx context.Context) (RuntimePublicKeys, error) {
	if err := v.ensure(ctx, v.runtime.proof, vaultTokenKind); err != nil {
		return RuntimePublicKeys{}, err
	}
	proof, err := v.describeToken(ctx, v.runtime.proof)
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	agreement, err := v.agreementKey(ctx)
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	return newRuntimePublicKeys(proof.versions[proof.latest], agreement.PublicKey())
}

// Agree returns the secret of the agreement key and a peer's key. Transit
// has no key agreement, so the key is unwrapped for this one exchange
// (ADR-0125). The buffers that held it are cleared; the copy crypto/ecdh
// makes for itself is out of reach and goes with the garbage collector.
func (v *Vault) Agree(ctx context.Context, peer *ecdh.PublicKey) ([]byte, error) {
	if _, err := peerPoint(peer); err != nil {
		return nil, err
	}
	key, err := v.agreementKey(ctx)
	if err != nil {
		return nil, err
	}
	return agree(key, peer)
}

// agreementKey unwraps the agreement key, generating it on first use.
func (v *Vault) agreementKey(ctx context.Context) (*ecdh.PrivateKey, error) {
	if v.store == nil {
		return nil, errors.New("signing: the Vault backend needs a store for the runtime's agreement key")
	}
	stored, err := v.store.Load(ctx)
	if errors.Is(err, ErrNoKey) {
		stored, err = v.createAgreementKey(ctx)
	}
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s: %w", v.runtime.agreement, err)
	}
	sealed, err := DecodeSealed(stored)
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s is not a wrapped key", v.runtime.agreement)
	}
	scalar, err := Open(ctx, v, sealed, v.agreementBinding())
	if err != nil {
		return nil, fmt.Errorf("signing: unwrap the runtime key %s: %w", v.runtime.agreement, err)
	}
	defer clear(scalar)
	key, err := ecdh.P256().NewPrivateKey(scalar)
	if err != nil {
		return nil, fmt.Errorf("signing: the runtime key %s is not a P-256 private key", v.runtime.agreement)
	}
	return key, nil
}

// createAgreementKey generates the agreement key and stores it wrapped.
// When another instance stored one first, that one is returned.
func (v *Vault) createAgreementKey(ctx context.Context) ([]byte, error) {
	key, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		return nil, fmt.Errorf("generate: %w", err)
	}
	scalar := key.Bytes()
	defer clear(scalar)
	sealed, err := Seal(ctx, v, scalar, v.agreementBinding())
	if err != nil {
		return nil, err
	}
	wrapped := sealed.Encode()
	err = v.store.Save(ctx, wrapped)
	if errors.Is(err, ErrKeyExists) {
		return v.store.Load(ctx) //nolint:wrapcheck // the caller names the key
	}
	if err != nil {
		return nil, fmt.Errorf("store: %w", err)
	}
	return wrapped, nil
}

// agreementBinding ties the wrapped key to its use and name, so that no
// other secret wrapped by the same Transit key opens as this one.
func (v *Vault) agreementBinding() []byte {
	return []byte("runtime-agreement-key:" + v.runtime.agreement)
}
