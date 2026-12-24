// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
)

// body is what is sealed of a push.
type body struct {
	To     string            `json:"to"`
	Params map[string]string `json:"params,omitempty"`
}

// errSealed says that a body does not open. It names nothing of it.
var errSealed = errors.New("push: the body of the push does not open")

// binding ties a sealed body to its push, so that it opens in no other row.
func binding(s Scope, id string) []byte {
	return []byte("ussd-push:" + s.Organization + ":" + s.App + ":" + s.Environment + ":" + id)
}

func gcm(key []byte) (cipher.AEAD, error) {
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, fmt.Errorf("push: the push key: %w", err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		return nil, fmt.Errorf("push: the push key: %w", err)
	}
	return aead, nil
}

// seal encrypts a body with AES-256-GCM; the nonce comes first.
func seal(key []byte, s Scope, id string, b body) ([]byte, error) {
	aead, err := gcm(key)
	if err != nil {
		return nil, err
	}
	plain, err := json.Marshal(b)
	if err != nil {
		return nil, errors.New("push: the body cannot be encoded")
	}
	defer clear(plain)
	nonce := make([]byte, aead.NonceSize(), aead.NonceSize()+len(plain)+aead.Overhead())
	if _, err := rand.Read(nonce); err != nil {
		return nil, fmt.Errorf("push: draw a nonce: %w", err)
	}
	return aead.Seal(nonce, nonce, plain, binding(s, id)), nil
}

// open decrypts the body of a push.
func open(key []byte, s Scope, id string, sealed []byte) (body, error) {
	aead, err := gcm(key)
	if err != nil {
		return body{}, err
	}
	if len(sealed) < aead.NonceSize() {
		return body{}, errSealed
	}
	plain, err := aead.Open(nil, sealed[:aead.NonceSize()], sealed[aead.NonceSize():], binding(s, id))
	if err != nil {
		return body{}, errSealed
	}
	defer clear(plain)
	var b body
	if err := json.Unmarshal(plain, &b); err != nil {
		return body{}, errSealed
	}
	return b, nil
}
