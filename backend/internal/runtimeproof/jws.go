// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimeproof

import (
	"bytes"
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"math/big"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

const (
	// algorithm is the only signature algorithm written or accepted.
	algorithm = "ES256"
	// coordinateSize is the size of a coordinate of P-256, and of each half
	// of a signature.
	coordinateSize = 32
	// pointForm is the first byte of an uncompressed point.
	pointForm = 4
)

// encoding is base64url without padding; strict, so that a value has one
// spelling.
var encoding = base64.RawURLEncoding.Strict()

// jwk is a public P-256 key. The fields are in the order RFC 7638 hashes
// them in.
type jwk struct {
	Crv string `json:"crv"`
	Kty string `json:"kty"`
	X   string `json:"x"`
	Y   string `json:"y"`
}

// newJWK returns the key of an uncompressed point.
func newJWK(point []byte) jwk {
	return jwk{
		Crv: "P-256", Kty: "EC",
		X: encoding.EncodeToString(point[1 : 1+coordinateSize]), Y: encoding.EncodeToString(point[1+coordinateSize:]),
	}
}

// agreement returns the key as one that agrees. It fails for a point that is
// not on the curve.
func (k jwk) agreement() (*ecdh.PublicKey, error) {
	if k.Crv != "P-256" || k.Kty != "EC" {
		return nil, errors.New("the key is not on P-256")
	}
	point := []byte{pointForm}
	for _, coordinate := range []string{k.X, k.Y} {
		b, err := encoding.DecodeString(coordinate)
		if err != nil || len(b) != coordinateSize {
			return nil, errors.New("a coordinate of the key is malformed")
		}
		point = append(point, b...)
	}
	key, err := ecdh.P256().NewPublicKey(point)
	if err != nil {
		return nil, errors.New("the key is not on P-256")
	}
	return key, nil
}

// proof returns the key as one that verifies.
func (k jwk) proof() (*ecdsa.PublicKey, error) {
	key, err := k.agreement()
	if err != nil {
		return nil, err
	}
	return ProofKey(key.Bytes())
}

// ProofKey returns the proof key of an uncompressed point of P-256.
func ProofKey(point []byte) (*ecdsa.PublicKey, error) {
	key, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), point)
	if err != nil {
		return nil, fmt.Errorf("runtimeproof: a proof key: %w", err)
	}
	return key, nil
}

// Point returns the uncompressed point of a proof key.
func Point(key *ecdsa.PublicKey) ([]byte, error) {
	if key == nil || key.Curve != elliptic.P256() {
		return nil, errors.New("runtimeproof: the proof key is not a P-256 key")
	}
	point, err := key.Bytes()
	if err != nil {
		return nil, fmt.Errorf("runtimeproof: a proof key: %w", err)
	}
	return point, nil
}

// maxBytes is the longest statement written or read (LIM-001).
func maxBytes() int {
	def, _ := limits.Lookup(limits.DPOPProofBytes)
	return int(def.Default)
}

// sign returns the compact JWS of a header and a payload. It fails when the
// backend signs with another key than the header names, which happens when the
// key is replaced between the two.
func sign(ctx context.Context, keys signing.RuntimeKeys, keyID string, header, payload any) (string, error) {
	h, err := json.Marshal(header)
	if err != nil {
		return "", fmt.Errorf("runtimeproof: encode a header: %w", err)
	}
	p, err := json.Marshal(payload)
	if err != nil {
		return "", fmt.Errorf("runtimeproof: encode a payload: %w", err)
	}
	input := encoding.EncodeToString(h) + "." + encoding.EncodeToString(p)
	signature, signedWith, err := keys.SignProof(ctx, []byte(input))
	if err != nil {
		return "", fmt.Errorf("runtimeproof: sign: %w", err)
	}
	if signedWith != keyID {
		return "", errors.New("runtimeproof: the proof key was replaced while it signed; try again")
	}
	out := input + "." + encoding.EncodeToString(signature)
	if len(out) > maxBytes() {
		return "", fmt.Errorf("runtimeproof: the statement has %d bytes, more than %d", len(out), maxBytes())
	}
	return out, nil
}

// statement is a compact JWS taken apart; nothing of it is verified.
type statement struct {
	header, payload, signature []byte
	// input is what the signature covers.
	input string
}

// split takes a compact JWS apart.
func split(token string) (statement, error) {
	if len(token) > maxBytes() {
		return statement{}, errors.New("it is too long")
	}
	parts := strings.Split(token, ".")
	if len(parts) != 3 {
		return statement{}, errors.New("it is not a compact JWS")
	}
	var decoded [3][]byte
	for i, part := range parts {
		// The decoder passes over line breaks, which would give one statement
		// many spellings.
		b, err := encoding.DecodeString(part)
		if err != nil || len(b) == 0 || strings.ContainsAny(part, "\r\n") {
			return statement{}, errors.New("it is not a compact JWS")
		}
		decoded[i] = b
	}
	return statement{header: decoded[0], payload: decoded[1], signature: decoded[2], input: parts[0] + "." + parts[1]}, nil
}

// verifies reports whether the signature is the key's.
func (s statement) verifies(key *ecdsa.PublicKey) bool {
	if key == nil || key.Curve != elliptic.P256() || len(s.signature) != 2*coordinateSize {
		return false
	}
	digest := sha256.Sum256([]byte(s.input))
	return ecdsa.Verify(key, digest[:], new(big.Int).SetBytes(s.signature[:coordinateSize]), new(big.Int).SetBytes(s.signature[coordinateSize:]))
}

// decodeStrict decodes JSON that is byte for byte what encoding the result
// gives. encoding/json alone would pass over unknown and repeated fields, and
// match names in any case.
func decodeStrict(raw []byte, into any) error {
	malformed := errors.New("a field is unknown, missing, repeated or malformed")
	if err := json.Unmarshal(raw, into); err != nil {
		return malformed
	}
	again, err := json.Marshal(into)
	if err != nil || !bytes.Equal(raw, again) {
		return malformed
	}
	return nil
}

// thumbprint is the RFC 7638 thumbprint of a proof key, by which a call names
// the key it is signed with.
func thumbprint(key *ecdsa.PublicKey) (string, error) {
	out, err := dpop.Thumbprint(key)
	if err != nil {
		return "", fmt.Errorf("runtimeproof: %w", err)
	}
	return out, nil
}
