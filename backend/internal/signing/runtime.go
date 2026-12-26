// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing

import (
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"errors"
	"fmt"
	"slices"
)

var (
	// ErrPeerKey is returned by Agree for a peer key that is not a point on
	// P-256.
	ErrPeerKey = errors.New("signing: the peer's key is not a P-256 public key")
	// ErrKeyUse is returned when a key is asked to do what it is not for: an
	// agreement key to sign, or another key to agree.
	ErrKeyUse = errors.New("signing: the key is not for this use")
	// ErrHelperTooOld is returned when the PKCS#11 helper does not know a
	// request.
	ErrHelperTooOld = errors.New("signing: the pkcs11 helper does not know this request: it is older than the server and must be upgraded with it")
)

// Names of a runtime's keys when the options give none.
const (
	defaultRuntimeProofKey     = "plux-runtime-proof"
	defaultRuntimeAgreementKey = "plux-runtime-agreement"
)

// RuntimeSecretSize is the length of the secret Agree returns.
const RuntimeSecretSize = 32

// RuntimeKeys is what a server runtime does with its two P-256 keys
// (USSD-032, ADR-0125): it signs the proofs of its calls to the api role
// and agrees on the content keys wrapped for it. Only the ussd role holds
// this capability, through RuntimeOnly, and no private key is reachable
// through it (L-3).
type RuntimeKeys interface {
	// SignProof signs a JWS signing input with the proof key. The signature
	// is in JOSE ES256 form, 64 bytes r followed by s, and the identifier
	// is that of the key that made it.
	SignProof(ctx context.Context, signingInput []byte) (signature []byte, keyID string, err error)
	// PublicKeys returns the public halves, for enrolment.
	PublicKeys(ctx context.Context) (RuntimePublicKeys, error)
	// Agree returns the ECDH secret of the agreement key and a peer's key:
	// the raw x-coordinate, 32 bytes. The caller derives a key from it,
	// never uses it as one, and clears it.
	Agree(ctx context.Context, peer *ecdh.PublicKey) (secret []byte, err error)
}

// RuntimePublicKeys are the public halves of a runtime's keys. The
// identifiers are computed as TokenKeyID computes them.
type RuntimePublicKeys struct {
	Proof                *ecdsa.PublicKey
	Agreement            *ecdh.PublicKey
	ProofID, AgreementID string
}

// newRuntimePublicKeys adds the identifiers.
func newRuntimePublicKeys(proof *ecdsa.PublicKey, agreement *ecdh.PublicKey) (RuntimePublicKeys, error) {
	proofID, err := pkixKeyID(proof)
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	agreementID, err := pkixKeyID(agreement)
	if err != nil {
		return RuntimePublicKeys{}, err
	}
	return RuntimePublicKeys{Proof: proof, Agreement: agreement, ProofID: proofID, AgreementID: agreementID}, nil
}

// RuntimeOnly narrows a backend to a runtime's keys. The ussd role is given
// this and never the backend itself, so it cannot reach release or token
// signing, even through a type assertion (L-3).
func RuntimeOnly(k RuntimeKeys) RuntimeKeys { return runtimeOnly{k: k} }

// runtimeOnly hides everything of a backend but the runtime's keys.
type runtimeOnly struct{ k RuntimeKeys }

// SignProof signs a proof's signing input.
func (o runtimeOnly) SignProof(ctx context.Context, signingInput []byte) ([]byte, string, error) {
	return o.k.SignProof(ctx, signingInput) //nolint:wrapcheck // a transparent narrowing
}

// PublicKeys returns the public halves.
func (o runtimeOnly) PublicKeys(ctx context.Context) (RuntimePublicKeys, error) {
	return o.k.PublicKeys(ctx) //nolint:wrapcheck // a transparent narrowing
}

// Agree returns the secret shared with a peer.
func (o runtimeOnly) Agree(ctx context.Context, peer *ecdh.PublicKey) ([]byte, error) {
	return o.k.Agree(ctx, peer) //nolint:wrapcheck // a transparent narrowing
}

// runtimeUse is what one of a runtime's keys is for.
type runtimeUse string

const (
	runtimeProof     runtimeUse = "proof"
	runtimeAgreement runtimeUse = "agreement"
)

// runtimeNames are the configured names of a runtime's keys.
type runtimeNames struct{ proof, agreement string }

// newRuntimeNames fills in the defaults and refuses a name that is not a
// key reference, one name for both keys, and a name the backend already
// uses for another key: one key serves one purpose.
func newRuntimeNames(proof, agreement string, taken ...string) (runtimeNames, error) {
	if proof == "" {
		proof = defaultRuntimeProofKey
	}
	if agreement == "" {
		agreement = defaultRuntimeAgreementKey
	}
	for _, name := range []string{proof, agreement} {
		if !keyRef.MatchString(name) {
			return runtimeNames{}, fmt.Errorf("signing: %q is not a valid key reference", name)
		}
		if slices.Contains(taken, name) {
			return runtimeNames{}, fmt.Errorf("signing: the runtime key %q is already the name of another key", name)
		}
	}
	if proof == agreement {
		return runtimeNames{}, fmt.Errorf("signing: the runtime's proof and agreement keys are both named %q", proof)
	}
	return runtimeNames{proof: proof, agreement: agreement}, nil
}

// peerPoint checks a peer's key and returns its uncompressed point. A key
// parsed by crypto/ecdh is on its curve and not the point at infinity; the
// point is parsed again all the same, because an exchange with a bad one
// gives the private key away.
func peerPoint(peer *ecdh.PublicKey) ([]byte, error) {
	if peer == nil || peer.Curve() != ecdh.P256() {
		return nil, ErrPeerKey
	}
	point := peer.Bytes()
	if _, err := ecdh.P256().NewPublicKey(point); err != nil {
		return nil, ErrPeerKey
	}
	return point, nil
}

// agree is the exchange for a backend that holds the key in the process.
func agree(key *ecdh.PrivateKey, peer *ecdh.PublicKey) ([]byte, error) {
	secret, err := key.ECDH(peer)
	if err != nil {
		return nil, ErrPeerKey
	}
	return secret, nil
}
