// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package pinenv seals a PIN to the institution that verifies it (USSD-021,
// ADR-0126).
//
// A PIN typed on USSD reaches Plux in clear, because the operator's network
// carries it that way. To make it worth as little as possible from there on, the
// process that receives it seals it at once to the institution's registered
// public key. Nothing behind that point, Plux's own services included, can read
// it. The envelope is bound to the app, the environment, the session, a nonce the
// institution accepts once and, for a transaction, the hash of what the person was
// shown, so a copied envelope is useless anywhere else.
//
// The construction is ECDH-ES on P-256, HKDF-SHA-256 and AES-256-GCM. It is
// written down step by step in docs/reference/ussd-auth-delegate.md, with vectors
// in schema/testdata/ussd/pin-envelope.
//
// All functions are safe for concurrent use.
package pinenv

import (
	"bytes"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/hkdf"
	"crypto/rand"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
)

// Version is the version of the envelope this package writes and reads.
const Version = 1

// NonceSize is the size of a binding's nonce: 128 bits.
const NonceSize = 16

// MaxSecretBytes is the longest secret an envelope holds.
const MaxSecretBytes = paddedSize - 1

const (
	// label separates this use of the institution's key from every other one.
	label = "plux/pin-envelope/v1"
	// paddedSize is the size every secret is padded to, so that the size of an
	// envelope does not tell how long the PIN is.
	paddedSize = 64
	scalarSize = 32
	pointSize  = 65
	keySize    = 32
	ivSize     = 12
	tagSize    = 16
	// scalarDraws bounds how often an ephemeral key is drawn again. A draw is
	// out of range about once in 2^32, so a second one that fails means a
	// broken random source.
	scalarDraws = 4
)

// ErrOpen is every reason an envelope does not open. The reasons are not told
// apart, so that a failure teaches a sender of forged envelopes nothing.
var ErrOpen = errors.New("pinenv: the envelope does not open")

// Binding is what an envelope is valid for. Both sides build it from what they
// know themselves; an envelope opens only when they agree.
type Binding struct {
	App, Environment, Session string
	// Nonce is fresh for each envelope. The institution accepts it once.
	Nonce [NonceSize]byte
	// SummaryHash is the SHA-256 of the canonical summary of a transaction, and
	// empty when the PIN only signs a person in.
	SummaryHash []byte
}

// check refuses a binding that binds less than it seems to.
func (b Binding) check() error {
	if b.App == "" || b.Environment == "" || b.Session == "" {
		return errors.New("pinenv: the binding lacks the app, the environment or the session")
	}
	if n := len(b.SummaryHash); n != 0 && n != sha256.Size {
		return fmt.Errorf("pinenv: a summary hash has %d bytes, not %d", sha256.Size, n)
	}
	return nil
}

// info is the key information: every part preceded by its length, so that no two
// bindings share an encoding.
func (b Binding) info() []byte {
	var out []byte
	for _, part := range [][]byte{
		[]byte(label), []byte(b.App), []byte(b.Environment), []byte(b.Session), b.Nonce[:], b.SummaryHash,
	} {
		out = binary.BigEndian.AppendUint32(out, uint32(len(part))) //nolint:gosec // G115: parts are identifiers and hashes, far below 4 GiB
		out = append(out, part...)
	}
	return out
}

// Seal seals secret to the institution's key. keyID names that key, so that the
// institution can replace it. random supplies the ephemeral key and the IV; nil
// means crypto/rand. The caller clears secret afterwards.
func Seal(secret []byte, to *ecdh.PublicKey, keyID string, b Binding, random io.Reader) (Envelope, error) {
	switch {
	case len(secret) == 0:
		return Envelope{}, errors.New("pinenv: the secret is empty")
	case len(secret) > MaxSecretBytes:
		return Envelope{}, fmt.Errorf("pinenv: the secret is longer than %d bytes", MaxSecretBytes)
	case to == nil || to.Curve() != ecdh.P256():
		return Envelope{}, errors.New("pinenv: the recipient's key is not a P-256 key")
	case keyID == "":
		return Envelope{}, errors.New("pinenv: the recipient's key has no ID")
	}
	if err := b.check(); err != nil {
		return Envelope{}, err
	}
	if random == nil {
		random = rand.Reader
	}
	ephemeral, err := newEphemeral(random)
	if err != nil {
		return Envelope{}, err
	}
	e := Envelope{
		KeyID:     keyID,
		Ephemeral: ephemeral.PublicKey().Bytes(),
		IV:        make([]byte, ivSize),
		Nonce:     b.Nonce,
	}
	if _, err := io.ReadFull(random, e.IV); err != nil {
		return Envelope{}, fmt.Errorf("pinenv: read an IV: %w", err)
	}
	info := b.info()
	aead, err := agree(ephemeral, to, e.Ephemeral, to.Bytes(), info)
	if err != nil {
		return Envelope{}, err
	}
	padded := make([]byte, paddedSize)
	defer clear(padded)
	padded[0] = byte(len(secret)) //nolint:gosec // G115: at most MaxSecretBytes, checked above
	copy(padded[1:], secret)
	e.Sealed = aead.Seal(nil, e.IV, padded, info)
	return e, nil
}

// Open is the institution's side of Seal. It exists for the reference delegate,
// the tests and the vectors; Plux holds no key it could be called with. Whatever is
// wrong with the envelope, the error is ErrOpen. The caller clears the secret.
func Open(e Envelope, key *ecdh.PrivateKey, b Binding) ([]byte, error) {
	if key == nil || key.Curve() != ecdh.P256() {
		return nil, errors.New("pinenv: the institution's key is not a P-256 key")
	}
	if err := b.check(); err != nil {
		return nil, err
	}
	if e.Nonce != b.Nonce || len(e.IV) != ivSize || len(e.Sealed) != paddedSize+tagSize {
		return nil, ErrOpen
	}
	ephemeral, err := parsePoint(e.Ephemeral)
	if err != nil {
		return nil, ErrOpen
	}
	info := b.info()
	aead, err := agree(key, ephemeral, e.Ephemeral, key.PublicKey().Bytes(), info)
	if err != nil {
		return nil, err
	}
	padded, err := aead.Open(nil, e.IV, e.Sealed, info)
	if err != nil {
		return nil, ErrOpen
	}
	defer clear(padded)
	size := int(padded[0])
	if size == 0 || size > MaxSecretBytes || !allZero(padded[1+size:]) {
		return nil, ErrOpen
	}
	return bytes.Clone(padded[1 : 1+size]), nil
}

// ParseRecipient reads the key an institution registers: an uncompressed P-256
// point. A point that is not on the curve is refused, because agreeing on a key with
// one would leak the ephemeral key.
func ParseRecipient(point []byte) (*ecdh.PublicKey, error) {
	key, err := parsePoint(point)
	if err != nil {
		return nil, errors.New("pinenv: the key is not an uncompressed point on P-256")
	}
	return key, nil
}

func parsePoint(point []byte) (*ecdh.PublicKey, error) {
	if len(point) != pointSize {
		return nil, ErrOpen
	}
	return ecdh.P256().NewPublicKey(point) //nolint:wrapcheck // both callers replace the error
}

// newEphemeral draws a one-time key from random. The standard library's generator
// ignores the reader it is given, and the vectors need a key they can choose.
func newEphemeral(random io.Reader) (*ecdh.PrivateKey, error) {
	scalar := make([]byte, scalarSize)
	defer clear(scalar)
	for range scalarDraws {
		if _, err := io.ReadFull(random, scalar); err != nil {
			return nil, fmt.Errorf("pinenv: read an ephemeral key: %w", err)
		}
		if key, err := ecdh.P256().NewPrivateKey(scalar); err == nil {
			return key, nil
		}
	}
	return nil, errors.New("pinenv: the random source yields no usable key")
}

// agree derives the envelope's key from one side's private and the other side's
// public key. The salt is both public points, so that the key belongs to this
// exchange alone.
func agree(own *ecdh.PrivateKey, peer *ecdh.PublicKey, ephemeral, recipient, info []byte) (cipher.AEAD, error) {
	shared, err := own.ECDH(peer)
	if err != nil {
		return nil, fmt.Errorf("pinenv: key agreement: %w", err)
	}
	defer clear(shared)
	key, err := hkdf.Key(sha256.New, shared, append(bytes.Clone(ephemeral), recipient...), string(info), keySize)
	if err != nil {
		return nil, fmt.Errorf("pinenv: derive the key: %w", err)
	}
	defer clear(key)
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, fmt.Errorf("pinenv: cipher: %w", err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		return nil, fmt.Errorf("pinenv: cipher mode: %w", err)
	}
	return aead, nil
}

func allZero(b []byte) bool {
	for _, c := range b {
		if c != 0 {
			return false
		}
	}
	return true
}
