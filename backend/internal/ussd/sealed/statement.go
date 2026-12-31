// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sealed

import (
	"bytes"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"math/big"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// Kind is what a statement says.
type Kind string

// The kinds.
const (
	// KindStart says that somebody has dialled: the hash is that of the number
	// in E.164 with its plus sign.
	KindStart Kind = "start"
	// KindSecret says that a secret was typed on the operator's line: the hash
	// is that of the canonical envelope.
	KindSecret Kind = "secret"
)

// DefaultType is the type of a statement where the institution sets none.
const DefaultType = "plux-ussd-input"

// lifetime is how long a statement may be used. The application keeps its jti
// for as long.
const lifetime = 5 * time.Minute

// instant is the form of a time: UTC with milliseconds.
const instant = "2006-01-02T15:04:05.000Z"

// reserved are the members that an institution cannot set itself.
var reserved = []string{"iss", "aud", "iat", "exp", "jti", "session", "kind", "hash", "network"}

// ErrStatement is every reason for which a statement does not hold.
var ErrStatement = errors.New("sealed: the statement does not hold")

// Naming is how an institution names its gateway in the statements.
type Naming struct {
	Type, Issuer string
	Audience     []string
	// Members are further members with a fixed value, such as the name of an
	// installation.
	Members map[string]string
}

// Check refuses a naming that a reader could mistake.
func (n Naming) Check() error {
	if n.Type == "" || n.Issuer == "" || len(n.Audience) == 0 {
		return errors.New("sealed: a statement needs a type, an issuer and an audience")
	}
	for name, v := range n.Members {
		if name == "" || v == "" {
			return errors.New("sealed: a further member of a statement is empty")
		}
		for _, r := range reserved {
			if name == r {
				return fmt.Errorf("sealed: the member %q of a statement is set by the gateway", name)
			}
		}
	}
	return nil
}

// Claim is what one statement says.
type Claim struct {
	Kind    Kind
	Session string
	Hash    [sha256.Size]byte
	// Network is the code of the operator's network, or empty.
	Network string
	// ID is the jti, never used twice.
	ID string
	At time.Time
}

// Signer signs statements with the gateway's own key.
type Signer struct {
	key    *ecdsa.PrivateKey
	keyID  string
	naming Naming
}

// NewSigner returns a signer. The key is on P-256.
func NewSigner(key *ecdsa.PrivateKey, keyID string, n Naming) (*Signer, error) {
	if key == nil || key.Curve != elliptic.P256() || !nameForm.MatchString(keyID) {
		return nil, errors.New("sealed: the gateway's key is not a named P-256 key")
	}
	if err := n.Check(); err != nil {
		return nil, err
	}
	return &Signer{key: key, keyID: keyID, naming: n}, nil
}

// halfOrder is half the order of the curve: a signature has the lower s, so that
// a statement has one text.
var halfOrder = new(big.Int).Rsh(elliptic.P256().Params().N, 1)

// Sign writes a statement in the compact form of a JSON Web Signature.
func (s *Signer) Sign(c Claim) (string, error) {
	header, err := canonical(map[string]any{"alg": "ES256", "kid": s.keyID, "typ": s.naming.Type})
	if err != nil {
		return "", err
	}
	members := map[string]any{
		"iss": s.naming.Issuer, "aud": s.naming.Audience, "jti": c.ID, "session": c.Session,
		"kind": string(c.Kind), "hash": b64.EncodeToString(c.Hash[:]),
		"iat": c.At.UTC().Format(instant), "exp": c.At.UTC().Add(lifetime).Format(instant),
	}
	if c.Network != "" {
		members["network"] = c.Network
	}
	for name, v := range s.naming.Members {
		members[name] = v
	}
	payload, err := canonical(members)
	if err != nil {
		return "", err
	}
	signed := b64.EncodeToString(header) + "." + b64.EncodeToString(payload)
	digest := sha256.Sum256([]byte(signed))
	r, sv, err := ecdsa.Sign(rand.Reader, s.key, digest[:])
	if err != nil {
		return "", fmt.Errorf("sealed: sign a statement: %w", err)
	}
	if sv.Cmp(halfOrder) > 0 {
		sv.Sub(elliptic.P256().Params().N, sv)
	}
	var sig [64]byte
	r.FillBytes(sig[:32])
	sv.FillBytes(sig[32:])
	return signed + "." + b64.EncodeToString(sig[:]), nil
}

func canonical(v map[string]any) ([]byte, error) {
	raw, err := json.Marshal(v)
	if err != nil {
		return nil, fmt.Errorf("sealed: %w", err)
	}
	return jcs.Canonicalize(raw, 2) //nolint:wrapcheck // names and texts
}

// Verify is the application's side: it checks form, type, signature, naming and
// times, and returns what the statement says. The caller compares session, kind
// and hash with what it has itself, and accepts a jti only once.
func Verify(statement string, key *ecdsa.PublicKey, keyID string, n Naming, now time.Time, tolerance time.Duration) (Claim, error) {
	parts := strings.Split(statement, ".")
	if len(statement) > MaxStatement || len(parts) != 3 || key == nil || key.Curve != elliptic.P256() {
		return Claim{}, ErrStatement
	}
	header, err := b64.DecodeString(parts[0])
	want, werr := canonical(map[string]any{"alg": "ES256", "kid": keyID, "typ": n.Type})
	if err != nil || werr != nil || !bytes.Equal(header, want) {
		return Claim{}, ErrStatement
	}
	sig, err := b64.DecodeString(parts[2])
	if err != nil || len(sig) != 64 {
		return Claim{}, ErrStatement
	}
	r, s := new(big.Int).SetBytes(sig[:32]), new(big.Int).SetBytes(sig[32:])
	digest := sha256.Sum256([]byte(parts[0] + "." + parts[1]))
	if s.Cmp(halfOrder) > 0 || !ecdsa.Verify(key, digest[:], r, s) {
		return Claim{}, ErrStatement
	}
	payload, err := b64.DecodeString(parts[1])
	if err != nil {
		return Claim{}, ErrStatement
	}
	return claimOf(payload, n, now, tolerance)
}

func claimOf(payload []byte, n Naming, now time.Time, tolerance time.Duration) (Claim, error) {
	var m map[string]any
	if json.Unmarshal(payload, &m) != nil {
		return Claim{}, ErrStatement
	}
	if again, err := canonical(m); err != nil || !bytes.Equal(again, payload) {
		return Claim{}, ErrStatement
	}
	text := func(name string) string {
		v, _ := m[name].(string)
		delete(m, name)
		return v
	}
	audience, _ := json.Marshal(m["aud"])
	named, _ := json.Marshal(n.Audience)
	delete(m, "aud")
	if !bytes.Equal(audience, named) || text("iss") != n.Issuer {
		return Claim{}, ErrStatement
	}
	for name, v := range n.Members {
		if text(name) != v {
			return Claim{}, ErrStatement
		}
	}
	from, err1 := time.Parse(instant, text("iat"))
	until, err2 := time.Parse(instant, text("exp"))
	hash, err3 := b64.DecodeString(text("hash"))
	c := Claim{Kind: Kind(text("kind")), Session: text("session"), Network: text("network"), ID: text("jti"), At: from}
	if err1 != nil || err2 != nil || err3 != nil || copy(c.Hash[:], hash) != sha256.Size || len(hash) != sha256.Size ||
		c.Kind != KindStart && c.Kind != KindSecret || c.Session == "" || c.ID == "" || len(m) != 0 ||
		from.After(now.Add(tolerance)) || !now.Before(until) {
		return Claim{}, ErrStatement
	}
	return c, nil
}
