// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing

import (
	"context"
	"crypto/ecdh"
	"errors"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/pkcs11pb"
)

// SignProof signs a proof's signing input with the proof key on the token.
func (p *PKCS11) SignProof(ctx context.Context, signingInput []byte) ([]byte, string, error) {
	return p.signES256(ctx, p.runtime.proof, signingInput)
}

// PublicKeys returns the public halves of the runtime's keys. They are read
// from the token each time: nothing else would notice that the operator
// replaced the agreement key, since a secret cannot be verified as a
// signature is.
func (p *PKCS11) PublicKeys(ctx context.Context) (RuntimePublicKeys, error) {
	p.forget(p.runtime.proof)
	p.forget(p.runtime.agreement)
	proof, err := p.ecKey(ctx, p.runtime.proof)
	if err != nil {
		return RuntimePublicKeys{}, fmt.Errorf("signing: the runtime key %s: %w", p.runtime.proof, err)
	}
	key, err := p.ecKey(ctx, p.runtime.agreement)
	if err != nil {
		return RuntimePublicKeys{}, fmt.Errorf("signing: the runtime key %s: %w", p.runtime.agreement, err)
	}
	agreement, err := key.ec.ECDH()
	if err != nil {
		return RuntimePublicKeys{}, fmt.Errorf("signing: the runtime key %s is not a key-agreement key", p.runtime.agreement)
	}
	return newRuntimePublicKeys(proof.ec, agreement)
}

// Agree asks the token for the secret of the agreement key and a peer's
// key. The helper refuses a key it does not hold as an agreement key with
// ErrKeyUse, and one of an older release answers ErrHelperTooOld.
func (p *PKCS11) Agree(ctx context.Context, peer *ecdh.PublicKey) ([]byte, error) {
	point, err := peerPoint(peer)
	if err != nil {
		return nil, err
	}
	resp, err := p.call(ctx, &pkcs11pb.Request{Request: &pkcs11pb.Request_Derive{
		Derive: &pkcs11pb.DeriveRequest{KeyRef: pkcs11URI(p.runtime.agreement), PeerPublicKey: point},
	}})
	if err != nil {
		return nil, err
	}
	reply, ok := resp.GetResponse().(*pkcs11pb.Response_Derive)
	if !ok {
		return nil, errors.New("signing: the helper answered a derive request with another kind of response")
	}
	secret := reply.Derive.GetSecret()
	if len(secret) != RuntimeSecretSize {
		clear(secret)
		return nil, errors.New("signing: the helper returned a secret of the wrong length")
	}
	return secret, nil
}
