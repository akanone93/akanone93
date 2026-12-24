// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimeproof

import (
	"context"
	"crypto/ecdsa"
	"crypto/rand"
	"crypto/sha256"
	"errors"
	"fmt"
	"time"

	"github.com/nightCode42/plux3/backend/internal/signing"
)

const (
	// Header is the request header that carries a call's proof.
	Header = "Plux-Runtime-Proof"
	// HeaderRuntimeID is the request header that names the calling runtime.
	HeaderRuntimeID = "Plux-Runtime-Id"
)

// Window is how far a proof's time may be from the verifier's clock, in either
// direction. A proof is therefore valid for twice as long at most, which is
// how long its identifier must be remembered.
const Window = 60 * time.Second

const (
	// callType is the type header of a call's proof.
	callType = "plux-runtime-proof+jwt"
	// idSize is the size of a proof's random identifier.
	idSize = 16
)

// Claims are what a call's proof says.
type Claims struct {
	RuntimeID string
	// Procedure is the full name of the RPC, such as
	// "/plux.internal.runtime.v1.RuntimeSyncService/GetManifest".
	Procedure string
	// Session is the text-channel session the call is made for, or "".
	Session string
	// BodyHash is the SHA-256 of the request message as it is sent, for a call
	// whose proof covers its body; nil for one whose does not.
	BodyHash []byte
	// ID identifies the proof, for the replay check, and IssuedAt is when it
	// was made. NewProof sets both.
	ID       string
	IssuedAt time.Time
}

// Expect is the call a proof must be for.
type Expect struct {
	RuntimeID string
	Procedure string
	// BodyHash is the SHA-256 of the message that was received. When it is
	// set, the proof must cover that message; when it is nil, the proof must
	// not claim to cover one, because nobody would check it.
	BodyHash []byte
}

// Refusal is every failure of Verify and KeyID. They all read the same, so
// that a caller learns nothing from trying.
type Refusal struct{ check string }

// Error returns the one text of a refusal.
func (*Refusal) Error() string { return "runtimeproof: the proof is not valid" }

// Check names what failed, for the log. It holds nothing of the proof.
func (r *Refusal) Check() string { return r.check }

// refuse returns the refusal for a failed check.
func refuse(check string) error { return &Refusal{check: check} }

// callHeader is the protected header of a call's proof.
type callHeader struct {
	Typ string `json:"typ"`
	Alg string `json:"alg"`
	Kid string `json:"kid"`
}

// callClaims is the payload of a call's proof.
type callClaims struct {
	RID string `json:"rid"`
	HTM string `json:"htm"`
	IAT int64  `json:"iat"`
	JTI string `json:"jti"`
	SID string `json:"sid,omitempty"`
	BDH string `json:"bdh,omitempty"`
}

// NewProof returns the proof of one call. It draws a fresh identifier, so a
// call that is sent again needs a new proof.
func NewProof(ctx context.Context, keys signing.RuntimeKeys, c Claims, now time.Time) (string, error) {
	if c.BodyHash != nil && len(c.BodyHash) != sha256.Size {
		return "", errors.New("runtimeproof: the hash of a body is a SHA-256")
	}
	public, err := keys.PublicKeys(ctx)
	if err != nil {
		return "", fmt.Errorf("runtimeproof: read the public keys: %w", err)
	}
	kid, err := thumbprint(public.Proof)
	if err != nil {
		return "", err
	}
	id := make([]byte, idSize)
	if _, err := rand.Read(id); err != nil {
		return "", fmt.Errorf("runtimeproof: draw an identifier: %w", err)
	}
	return sign(ctx, keys, public.ProofID,
		callHeader{Typ: callType, Alg: algorithm, Kid: kid},
		callClaims{RID: c.RuntimeID, HTM: c.Procedure, IAT: now.Unix(), JTI: encoding.EncodeToString(id), SID: c.Session, BDH: encoding.EncodeToString(c.BodyHash)})
}

// KeyID returns the thumbprint of the key a proof says it is signed with, so
// that the caller can find the key. Nothing is verified yet.
func KeyID(proof string) (string, error) {
	_, h, err := callHeaderOf(proof)
	return h.Kid, err
}

// callHeaderOf takes a proof apart and reads its header.
func callHeaderOf(proof string) (statement, callHeader, error) {
	s, err := split(proof)
	if err != nil {
		return statement{}, callHeader{}, refuse("format")
	}
	var h callHeader
	if err := decodeStrict(s.header, &h); err != nil {
		return statement{}, callHeader{}, refuse("header")
	}
	if h.Typ != callType {
		return statement{}, callHeader{}, refuse("type")
	}
	if h.Alg != algorithm {
		return statement{}, callHeader{}, refuse("algorithm")
	}
	return s, h, nil
}

// Verify checks that a proof was made with a key for the expected call, within
// Window of now. The caller checks for replay with the claims' identifier.
func Verify(proof string, key *ecdsa.PublicKey, e Expect, now time.Time) (Claims, error) {
	s, h, err := callHeaderOf(proof)
	if err != nil {
		return Claims{}, err
	}
	if kid, err := thumbprint(key); err != nil || kid != h.Kid {
		return Claims{}, refuse("key")
	}
	if !s.verifies(key) {
		return Claims{}, refuse("signature")
	}
	var c callClaims
	if err := decodeStrict(s.payload, &c); err != nil {
		return Claims{}, refuse("claims")
	}
	if e.RuntimeID == "" || c.RID != e.RuntimeID {
		return Claims{}, refuse("runtime")
	}
	if e.Procedure == "" || c.HTM != e.Procedure {
		return Claims{}, refuse("procedure")
	}
	if c.BDH != encoding.EncodeToString(e.BodyHash) {
		return Claims{}, refuse("body")
	}
	if id, err := encoding.DecodeString(c.JTI); err != nil || len(id) != idSize {
		return Claims{}, refuse("identifier")
	}
	if c.IAT <= 0 || c.IAT > maxTime {
		return Claims{}, refuse("time")
	}
	issued := time.Unix(c.IAT, 0).UTC()
	if now.Sub(issued).Abs() > Window {
		return Claims{}, refuse("time")
	}
	return Claims{RuntimeID: c.RID, Procedure: c.HTM, Session: c.SID, BodyHash: e.BodyHash, ID: c.JTI, IssuedAt: issued}, nil
}
