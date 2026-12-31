// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package sealed is the envelope of a secret that was typed at the USSD gateway
// of an institution, and the statement by which the gateway says that somebody
// has dialled or typed (CR-0007, docs/reference/ussd-gateway.md).
//
// An envelope is HPKE (RFC 9180) in base mode with DHKEM(P-256, HKDF-SHA256),
// HKDF-SHA256 and AES-256-GCM. It opens only for the application, the session,
// the content and the text that the person has read. A statement is a JSON Web
// Signature with ES256 over the hash of one envelope or one phone number.
//
// Invariants:
//   - No error, no formatted value and no log holds a secret or says why an
//     envelope does not open.
//   - An envelope and a statement have one form: what is not written as this
//     package writes it is refused.
package sealed

import (
	"bytes"
	"crypto/ecdh"
	"crypto/hpke"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"regexp"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// The sizes of the parts.
const (
	// MaxSecret is the longest secret in bytes.
	MaxSecret = 63
	// MaxEnvelope bounds an envelope that is read.
	MaxEnvelope = 2048
	// MaxStatement bounds a statement that is read.
	MaxStatement = 4096

	paddedSize = MaxSecret + 1
	tagSize    = 16
	pointSize  = 65
	version    = "1"
	label      = "plux/secret-envelope/v1"
	redacted   = "[redacted]"
)

// ErrOpen is every reason for which an envelope does not open. The reasons are
// not told apart, so that a failure teaches a forger nothing.
var ErrOpen = errors.New("sealed: the envelope does not open")

var nameForm = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:/-]{0,199}$`)

// Name says whether a text can stand as a nonce or an ID in a binding.
func Name(s string) bool { return nameForm.MatchString(s) }

// Binding is what an envelope is valid for. The application builds it from what
// it knows itself.
type Binding struct {
	// Application is the name that the institution gave its application in the
	// configuration of the gateway.
	Application string
	// Session is the gateway's ID of the session.
	Session string
	// ID and Nonce are those the application gave for this secret. ID may be
	// empty.
	ID, Nonce string
	// Bound is the SHA-256 of the signed bytes of the confirmation: challenge,
	// content and what was shown (confirm.Signed).
	Bound [sha256.Size]byte
}

func (b Binding) check() error {
	if !nameForm.MatchString(b.Application) || !nameForm.MatchString(b.Session) || !nameForm.MatchString(b.Nonce) ||
		b.ID != "" && !nameForm.MatchString(b.ID) || b.Bound == [sha256.Size]byte{} {
		return errors.New("sealed: the binding lacks the application, the session, the nonce or the content")
	}
	return nil
}

// info puts the length before every part, so that no two bindings share it.
func (b Binding) info(keyID string) []byte {
	var out []byte
	for _, part := range []string{label, b.Application, keyID, b.Session, b.ID, b.Nonce, string(b.Bound[:])} {
		out = binary.BigEndian.AppendUint32(out, uint32(len(part))) //nolint:gosec // G115: names of at most 200 bytes
		out = append(out, part...)
	}
	return out
}

// Envelope is a sealed secret. It holds nothing a reader could use, and still
// prints as nothing.
type Envelope struct {
	keyID, session, id, nonce string
	bound                     [sha256.Size]byte
	enc, sealed               []byte
}

// String keeps an envelope out of logs (SEC-092).
func (Envelope) String() string { return redacted }

// GoString does the same for %#v.
func (Envelope) GoString() string { return redacted }

// LogValue does the same for structured logs.
func (Envelope) LogValue() slog.Value { return slog.StringValue(redacted) }

// KeyID names the key of the application that opens the envelope.
func (e Envelope) KeyID() string { return e.keyID }

// Session is the session the envelope says it was sealed for. Like ID and Nonce
// it is proven only when the envelope opens.
func (e Envelope) Session() string { return e.session }

// ID is the ID of the binding.
func (e Envelope) ID() string { return e.id }

// Nonce is the one-time value of the binding.
func (e Envelope) Nonce() string { return e.nonce }

// Seal closes a secret to the application's P-256 key. The caller clears secret
// afterwards.
func Seal(secret []byte, to *ecdh.PublicKey, keyID string, b Binding) (Envelope, error) {
	if len(secret) == 0 || len(secret) > MaxSecret {
		return Envelope{}, fmt.Errorf("sealed: a secret has 1 to %d bytes", MaxSecret)
	}
	if to == nil || to.Curve() != ecdh.P256() || !nameForm.MatchString(keyID) {
		return Envelope{}, errors.New("sealed: the application's key is not a named P-256 key")
	}
	if err := b.check(); err != nil {
		return Envelope{}, err
	}
	public, err := hpke.NewDHKEMPublicKey(to)
	if err != nil {
		return Envelope{}, fmt.Errorf("sealed: the application's key: %w", err)
	}
	enc, sender, err := hpke.NewSender(public, hpke.HKDFSHA256(), hpke.AES256GCM(), b.info(keyID))
	if err != nil {
		return Envelope{}, fmt.Errorf("sealed: %w", err)
	}
	var padded [paddedSize]byte
	defer clear(padded[:])
	padded[0] = byte(len(secret)) //nolint:gosec // G115: at most MaxSecret
	copy(padded[1:], secret)
	ct, err := sender.Seal(b.Bound[:], padded[:])
	if err != nil {
		return Envelope{}, fmt.Errorf("sealed: %w", err)
	}
	return Envelope{keyID: keyID, session: b.Session, id: b.ID, nonce: b.Nonce, bound: b.Bound, enc: enc, sealed: ct}, nil
}

// Open is the application's side. Whatever is wrong, the error is ErrOpen. The
// caller clears the secret, and accepts the nonce of an envelope only once.
func Open(e Envelope, key *ecdh.PrivateKey, b Binding) ([]byte, error) {
	if key == nil || key.Curve() != ecdh.P256() || b.check() != nil ||
		e.session != b.Session || e.id != b.ID || e.nonce != b.Nonce || e.bound != b.Bound {
		return nil, ErrOpen
	}
	private, err := hpke.NewDHKEMPrivateKey(key)
	if err != nil {
		return nil, ErrOpen
	}
	recipient, err := hpke.NewRecipient(e.enc, private, hpke.HKDFSHA256(), hpke.AES256GCM(), b.info(e.keyID))
	if err != nil {
		return nil, ErrOpen
	}
	padded, err := recipient.Open(b.Bound[:], e.sealed)
	if err != nil {
		return nil, ErrOpen
	}
	defer clear(padded)
	if len(padded) != paddedSize || padded[0] == 0 || padded[0] > MaxSecret {
		return nil, ErrOpen
	}
	n := int(padded[0]) + 1
	if len(bytes.TrimLeft(padded[n:], "\x00")) != 0 {
		return nil, ErrOpen
	}
	return bytes.Clone(padded[1:n]), nil
}

// wire is the JSON object of an envelope.
type wire struct {
	V       string `json:"v"`
	KeyID   string `json:"kid"`
	Session string `json:"session"`
	ID      string `json:"id,omitempty"`
	Nonce   string `json:"nonce"`
	Bound   string `json:"bound"`
	Enc     string `json:"enc"`
	Sealed  string `json:"ct"`
}

var b64 = base64.RawURLEncoding.Strict()

// Canonical returns the bytes of the envelope, which a statement covers.
func (e Envelope) Canonical() ([]byte, error) {
	if !nameForm.MatchString(e.keyID) || !nameForm.MatchString(e.session) || !nameForm.MatchString(e.nonce) ||
		e.id != "" && !nameForm.MatchString(e.id) || len(e.enc) != pointSize || len(e.sealed) != paddedSize+tagSize {
		return nil, ErrOpen
	}
	raw, err := json.Marshal(wire{
		V: version, KeyID: e.keyID, Session: e.session, ID: e.id, Nonce: e.nonce,
		Bound: b64.EncodeToString(e.bound[:]), Enc: b64.EncodeToString(e.enc), Sealed: b64.EncodeToString(e.sealed),
	})
	if err != nil {
		return nil, ErrOpen
	}
	return jcs.Canonicalize(raw, 1) //nolint:wrapcheck // short texts of plain letters
}

// Parse reads the canonical bytes of an envelope.
func Parse(data []byte) (Envelope, error) {
	var w wire
	if len(data) > MaxEnvelope || strict(data, &w) != nil || w.V != version {
		return Envelope{}, ErrOpen
	}
	e := Envelope{keyID: w.KeyID, session: w.Session, id: w.ID, nonce: w.Nonce}
	bound, err := b64.DecodeString(w.Bound)
	if err != nil || copy(e.bound[:], bound) != len(e.bound) || len(bound) != len(e.bound) {
		return Envelope{}, ErrOpen
	}
	if e.enc, err = b64.DecodeString(w.Enc); err != nil {
		return Envelope{}, ErrOpen
	}
	if e.sealed, err = b64.DecodeString(w.Sealed); err != nil {
		return Envelope{}, ErrOpen
	}
	if again, err := e.Canonical(); err != nil || !bytes.Equal(again, data) {
		return Envelope{}, ErrOpen
	}
	return e, nil
}

func strict(data []byte, v any) error {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	return dec.Decode(v) //nolint:wrapcheck // every caller replaces it
}
