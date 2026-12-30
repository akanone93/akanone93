// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package people

import (
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/hkdf"
	"crypto/rand"
	"crypto/sha256"
	"errors"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// sealInfo separates the key of the identities from every other use of an
// app's session key.
const sealInfo = "plux/text-identity/v1"

// keySize is the size of the derived key.
const keySize = 32

// sealer closes the identity of one session with the key of its app
// (CHN-012). What was sealed for another session does not open.
type sealer struct {
	key []byte
	id  string
	// open returns the key with an identifier, which can be an older one.
	open func(id string) ([]byte, error)
	// session is authenticated with the state.
	session []byte
}

func (p *People) sealer(ctx context.Context, s sessions.Step) (sealer, error) {
	key, id, err := p.o.Keys.SessionKey(ctx, s.Organization, s.App)
	if err != nil {
		return sealer{}, fmt.Errorf("people: read the session key: %w", err)
	}
	if id == "" || len(id) > 255 {
		return sealer{}, errors.New("people: the session key has no usable identifier")
	}
	return sealer{
		key: key, id: id, session: []byte(s.App + "\x00" + s.Environment + "\x00" + s.Session),
		open: func(id string) ([]byte, error) { return p.o.Keys.OpenKey(ctx, s.Organization, s.App, id) },
	}, nil
}

func cipherOf(key []byte) (cipher.AEAD, error) {
	derived, err := hkdf.Key(sha256.New, key, nil, sealInfo, keySize)
	if err != nil {
		return nil, fmt.Errorf("people: derive the key: %w", err)
	}
	block, err := aes.NewCipher(derived)
	if err != nil {
		return nil, fmt.Errorf("people: %w", err)
	}
	out, err := cipher.NewGCM(block)
	if err != nil {
		return nil, fmt.Errorf("people: %w", err)
	}
	return out, nil
}

// Seal returns the length and the identifier of the key, the nonce and the
// ciphertext.
func (s sealer) Seal(plain []byte) ([]byte, error) {
	a, err := cipherOf(s.key)
	if err != nil {
		return nil, err
	}
	out := append([]byte{byte(len(s.id))}, s.id...) //nolint:gosec // sealer refuses a longer ID
	nonce := make([]byte, a.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return nil, fmt.Errorf("people: draw a nonce: %w", err)
	}
	return a.Seal(append(out, nonce...), nonce, plain, s.session), nil
}

// errSealed says only that something does not open.
var errSealed = errors.New("people: the sealed identity does not open")

// Open is the reverse of Seal.
func (s sealer) Open(sealed []byte) ([]byte, error) {
	if len(sealed) == 0 || len(sealed) < 1+int(sealed[0]) {
		return nil, errSealed
	}
	id, rest := string(sealed[1:1+int(sealed[0])]), sealed[1+int(sealed[0]):]
	key := s.key
	if id != s.id {
		var err error
		if key, err = s.open(id); err != nil {
			return nil, fmt.Errorf("people: read an older session key: %w", err)
		}
	}
	a, err := cipherOf(key)
	if err != nil {
		return nil, err
	}
	if len(rest) < a.NonceSize() {
		return nil, errSealed
	}
	plain, err := a.Open(nil, rest[:a.NonceSize()], rest[a.NonceSize():], s.session)
	if err != nil {
		return nil, errSealed
	}
	return plain, nil
}
