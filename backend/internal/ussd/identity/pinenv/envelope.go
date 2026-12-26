// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package pinenv

import (
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
)

// Envelope is a sealed PIN. Only the institution can open it, and it is still kept
// out of logs: a PIN has so few values that nothing derived from one belongs there.
type Envelope struct {
	// KeyID names the institution's key the envelope is sealed to.
	KeyID string
	// Ephemeral is the one-time public key, an uncompressed point of 65 bytes.
	Ephemeral []byte
	// IV is the 96-bit initialisation vector.
	IV []byte
	// Sealed is the padded secret under AES-256-GCM, with its tag.
	Sealed []byte
	// Nonce is the binding's nonce, which the institution accepts once.
	Nonce [NonceSize]byte
}

const redacted = "pin-envelope:redacted"

// String hides the envelope.
func (Envelope) String() string { return redacted }

// GoString hides the envelope from %#v.
func (Envelope) GoString() string { return redacted }

// LogValue hides the envelope from structured logs.
func (Envelope) LogValue() slog.Value { return slog.StringValue(redacted) }

// wire is the JSON form; its byte strings are base64url without padding.
type wire struct {
	V     int    `json:"v"`
	KID   string `json:"kid"`
	EPK   string `json:"epk"`
	IV    string `json:"iv"`
	CT    string `json:"ct"`
	Nonce string `json:"nonce"`
}

// MarshalJSON writes the form the auth delegate receives.
func (e Envelope) MarshalJSON() ([]byte, error) {
	b64 := base64.RawURLEncoding.EncodeToString
	out, err := json.Marshal(wire{
		V: Version, KID: e.KeyID, EPK: b64(e.Ephemeral), IV: b64(e.IV), CT: b64(e.Sealed), Nonce: b64(e.Nonce[:]),
	})
	if err != nil {
		return nil, fmt.Errorf("pinenv: write an envelope: %w", err)
	}
	return out, nil
}

// UnmarshalJSON reads what MarshalJSON writes. Its errors carry nothing of the
// input.
func (e *Envelope) UnmarshalJSON(data []byte) error {
	var w wire
	if err := json.Unmarshal(data, &w); err != nil {
		return errors.New("pinenv: the envelope is not the JSON object of the contract")
	}
	if w.V != Version {
		return fmt.Errorf("pinenv: the envelope's version is not %d", Version)
	}
	if w.KID == "" {
		return errors.New("pinenv: the envelope names no key")
	}
	read := Envelope{KeyID: w.KID}
	var nonce []byte
	for _, f := range []struct {
		name, text string
		size       int
		to         *[]byte
	}{
		{"epk", w.EPK, pointSize, &read.Ephemeral},
		{"iv", w.IV, ivSize, &read.IV},
		{"ct", w.CT, paddedSize + tagSize, &read.Sealed},
		{"nonce", w.Nonce, NonceSize, &nonce},
	} {
		b, err := base64.RawURLEncoding.Strict().DecodeString(f.text)
		if err != nil || len(b) != f.size {
			return fmt.Errorf("pinenv: member %s is not %d bytes in base64url", f.name, f.size)
		}
		*f.to = b
	}
	copy(read.Nonce[:], nonce)
	*e = read
	return nil
}
