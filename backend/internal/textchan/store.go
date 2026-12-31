// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/hkdf"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Keys are the session keys of the apps, 32 bytes each.
type Keys interface {
	// SessionKey returns the current key of an app and its ID. A session is
	// found by a hash under this key, so changing it ends the sessions that
	// are open; the ID never repeats for another key.
	SessionKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
	// OpenKey returns the key with the ID a record names.
	OpenKey(ctx context.Context, organization, app, id string) ([]byte, error)
}

// Cache is what the engine needs of the shared cache.
type Cache interface {
	cache.Cache
	cache.Swapper
}

const (
	// sealFormat is the first byte of a sealed record.
	sealFormat = 1
	// keySize is the size of an app's session key and of AES-256.
	keySize = 32
	// sealInfo separates the encryption key from every other use of the
	// app's key.
	sealInfo = "plux/text-session/v1"
	// repeatWindow is how long the same reply counts as a repeated delivery
	// when the gateway numbers nothing: longer than gateways take to retry.
	repeatWindow = 10 * time.Second
)

// errTooLarge says that a record is above ussd.sessionStateBytes.
var errTooLarge = errors.New("the session state is larger than ussd.sessionStateBytes")

// state is where a session stands.
type state uint8

const (
	// live waits for a reply.
	live state = iota
	// ended is kept for its last text, which a repeated delivery gets.
	ended
	// replaced ended because the person began another session.
	replaced
	// stopped was ended by the gateway before its first text was stored.
	stopped
)

// record is a session between two contacts. The app, the environment and the
// session it belongs to are authenticated with it rather than repeated in it.
type record struct {
	// Version counts the writes; a write replaces only the version it read.
	Version uint64 `json:"version"`
	State   state  `json:"state,omitempty"`
	// Release is the sequence of the release the run is pinned to (CHN-013).
	Release  int64  `json:"release,omitempty"`
	Sequence uint64 `json:"sequence,omitempty"`
	Part     int    `json:"part,omitempty"`
	// Invalid says that the text stands under the notice of a reply that was
	// not understood, which moves the borders of the parts.
	Invalid bool `json:"invalid,omitempty"`
	Text    Text `json:"text"`
	// Input is a keyed hash of the last reply, only for a gateway that
	// numbers nothing (CHN-014). The reply itself is never kept.
	Input []byte `json:"input,omitempty"`
	// Interrupted is what the person is told should the session end here
	// (USSD-019).
	Interrupted string    `json:"interrupted,omitempty"`
	StartedAt   time.Time `json:"startedAt"`
	SteppedAt   time.Time `json:"steppedAt"`
	Screens     int       `json:"screens,omitempty"`
	Person      string    `json:"person,omitempty"`
	Locale      string    `json:"locale,omitempty"`

	// snapshot follows the rest as raw bytes: base64 would cost a third of
	// the room.
	snapshot []byte
}

// place is where the state of a session is, with what opens it. Its hashes
// show nothing of the gateway's session or the person (CHN-012).
type place struct {
	organization, app, environment string
	// session and person are keyed hashes; person is empty when the person
	// is not known.
	session, person string
	key             []byte
	keyID           string
	// bounds are those of the app.
	bounds bounds
}

// store keeps sessions in the shared cache. Each of its errors carries
// PLX-4501: there is no second place to look, because a state that may be
// old can hold a payment that was made since (CHN-012).
type store struct {
	cache   Cache
	keys    Keys
	channel string
	now     func() time.Time
}

// unavailable wraps a failure of the cache or the keys.
func unavailable(err error, what string) error {
	return plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "%s", what)
}

// place finds where the session of a contact is kept, and within which bounds.
func (s *store) place(ctx context.Context, c Contact, within bounds) (place, error) {
	key, id, err := s.keys.SessionKey(ctx, c.Organization, c.App)
	if err != nil {
		return place{}, unavailable(err, "the session key of the app is not available")
	}
	if len(key) != keySize || len(id) > 0xff {
		return place{}, unavailable(fmt.Errorf("a session key has %d bytes, not %d", len(key), keySize), "the session key of the app is not usable")
	}
	p := place{organization: c.Organization, app: c.App, environment: c.Environment, key: key, keyID: id, bounds: within}
	p.session = p.hash("session", c.Environment, c.Session)
	if c.Person != "" {
		p = p.of(c.Person)
	}
	return p, nil
}

// of returns the place with the person. The environment is not part of the
// hash: a person has one session with an app (CHN-031).
func (p place) of(person string) place {
	p.person = p.hash("person", person)
	return p
}

// hash is a keyed hash of the parts for use in a key of the cache.
func (p place) hash(parts ...string) string {
	return base64.RawURLEncoding.EncodeToString(p.mac(parts...))
}

func (p place) mac(parts ...string) []byte {
	m := hmac.New(sha256.New, p.key)
	m.Write(joined(parts...))
	return m.Sum(nil)
}

// joined puts the length before each part, so that no two lists of parts give
// the same bytes.
func joined(parts ...string) []byte {
	var b []byte
	for _, part := range parts {
		b = binary.BigEndian.AppendUint32(b, uint32(len(part))) //nolint:gosec // the parts are identifiers and one bounded reply
		b = append(b, part...)
	}
	return b
}

// input is the hash that recognises a repeated reply.
func (p place) input(c Contact) []byte {
	if c.Sealed != nil {
		return p.mac("input", p.session, c.Sealed.Envelope, c.Sealed.Statement)
	}
	return p.mac("input", p.session, c.Sent)
}

func (s *store) recordKey(p place) string { return "text:" + s.channel + ":" + p.session }
func (s *store) claimKey(p place) string  { return "text-claim:" + s.channel + ":" + p.session }
func (s *store) personKey(p place) string { return "text-person:" + s.channel + ":" + p.person }

// load returns the session at p and the bytes it was read from, which a
// later save must still find. The record is nil when there is no session or
// it has expired.
func (s *store) load(ctx context.Context, p place) (*record, []byte, error) {
	raw, ok, err := s.cache.Get(ctx, s.recordKey(p))
	if err != nil {
		return nil, nil, unavailable(err, "the session state could not be read")
	}
	if !ok {
		return nil, nil, nil
	}
	r, err := s.open(ctx, p, raw)
	if err != nil {
		return nil, nil, unavailable(err, "the session state could not be opened")
	}
	// The cache rounds lifetimes up to seconds.
	if !r.SteppedAt.Add(p.bounds.lifetime).After(s.now()) {
		return nil, raw, nil
	}
	return r, raw, nil
}

// save stores r in place of old and reports whether old was still there. The
// lifetime counts from the step r stands for.
func (s *store) save(ctx context.Context, p place, old []byte, r *record) (bool, error) {
	sealed, err := s.seal(p, r)
	if err != nil {
		return false, unavailable(err, "the session state could not be sealed")
	}
	ok, err := s.cache.CompareAndSwap(ctx, s.recordKey(p), old, sealed, p.bounds.lifetime)
	if err != nil {
		return false, unavailable(err, "the session state could not be written")
	}
	return ok, nil
}

// remove deletes the session if it is still the one that was read.
func (s *store) remove(ctx context.Context, p place, old []byte) (bool, error) {
	ok, err := s.cache.CompareAndDelete(ctx, s.recordKey(p), old)
	if err != nil {
		return false, unavailable(err, "the session state could not be removed")
	}
	return ok, nil
}

// discard deletes whatever is at p after a write that may or may not have
// happened: neither version may be continued.
func (s *store) discard(ctx context.Context, p place) error {
	if err := s.cache.Delete(ctx, s.recordKey(p)); err != nil {
		return unavailable(err, "the session state could not be removed")
	}
	return nil
}

// claim reserves the session for one contact and reports whether it got it.
// It ends by itself when the instance that took it stops.
func (s *store) claim(ctx context.Context, p place, token []byte, ttl time.Duration) (bool, error) {
	ok, err := s.cache.SetNX(ctx, s.claimKey(p), token, ttl)
	if err != nil {
		return false, unavailable(err, "the session could not be claimed")
	}
	return ok, nil
}

// claimed reports whether a contact is at work on the session.
func (s *store) claimed(ctx context.Context, p place) (bool, error) {
	_, ok, err := s.cache.Get(ctx, s.claimKey(p))
	if err != nil {
		return false, unavailable(err, "the claim of the session could not be read")
	}
	return ok, nil
}

// release gives the claim back. A failure only makes the next contact wait
// until the claim ends by itself.
func (s *store) release(ctx context.Context, p place, token []byte) {
	_, _ = s.cache.CompareAndDelete(ctx, s.claimKey(p), token)
}

// pointer is what the person's key holds while the session at p is theirs.
func (p place) pointer() []byte { return []byte(p.session + " " + p.environment) }

// held returns the place of the session that is the person's now.
func (s *store) held(ctx context.Context, p place) (other place, found bool, err error) {
	pointer, ok, err := s.cache.Get(ctx, s.personKey(p))
	if err != nil {
		return place{}, false, unavailable(err, "the person's session could not be looked up")
	}
	return p.pointed(pointer), ok, nil
}

// pointed is the place a pointer of the same person names.
func (p place) pointed(pointer []byte) place {
	p.session, p.environment, _ = strings.Cut(string(pointer), " ")
	return p
}

// takeOver makes the session at p the person's only one and returns the place
// of the one it was before (CHN-031).
func (s *store) takeOver(ctx context.Context, p place) (other place, found bool, err error) {
	mine := p.pointer()
	for {
		held, ok, err := s.cache.Get(ctx, s.personKey(p))
		if err != nil {
			return place{}, false, unavailable(err, "the person's session could not be looked up")
		}
		if !ok {
			held = nil
		}
		swapped, err := s.cache.CompareAndSwap(ctx, s.personKey(p), held, mine, p.bounds.lifetime)
		if err != nil {
			return place{}, false, unavailable(err, "the person's session could not be recorded")
		}
		if !swapped {
			// Another session of the person came in between; it is the one to
			// end now.
			continue
		}
		if !ok || bytes.Equal(held, mine) {
			return place{}, false, nil
		}
		return p.pointed(held), true, nil
	}
}

// keep extends the pointer of the person to the session at p.
func (s *store) keep(ctx context.Context, p place) error {
	if p.person == "" {
		return nil
	}
	if _, err := s.cache.CompareAndSwap(ctx, s.personKey(p), p.pointer(), p.pointer(), p.bounds.lifetime); err != nil {
		return unavailable(err, "the person's session could not be recorded")
	}
	return nil
}

// forget removes the pointer of the person if it still names p. One that
// stays names a session that is over, which the next one finds out.
func (s *store) forget(ctx context.Context, p place) {
	if p.person != "" {
		_, _ = s.cache.CompareAndDelete(ctx, s.personKey(p), p.pointer())
	}
}

// aead returns the cipher of an app's key.
func aead(key []byte) (cipher.AEAD, error) {
	if len(key) != keySize {
		return nil, fmt.Errorf("a session key has %d bytes, not %d", len(key), keySize)
	}
	derived, err := hkdf.Key(sha256.New, key, nil, sealInfo, keySize)
	if err != nil {
		return nil, fmt.Errorf("derive the encryption key: %w", err)
	}
	block, err := aes.NewCipher(derived)
	if err != nil {
		return nil, fmt.Errorf("create the cipher: %w", err)
	}
	a, err := cipher.NewGCM(block)
	if err != nil {
		return nil, fmt.Errorf("create the cipher: %w", err)
	}
	return a, nil
}

// bound is what a sealed record is good for: one version of one session of
// one environment of an app on a channel. Anywhere else it does not open.
func (s *store) bound(p place, version uint64) []byte {
	b := joined(s.channel, p.app, p.environment, s.recordKey(p))
	return binary.BigEndian.AppendUint64(append([]byte{sealFormat}, b...), version)
}

// seal encrypts r: the format, the ID of the key, the version, the nonce and
// the encrypted record, whose head is JSON.
func (s *store) seal(p place, r *record) ([]byte, error) {
	head, err := json.Marshal(r)
	if err != nil {
		return nil, fmt.Errorf("encode the session state: %w", err)
	}
	a, err := aead(p.key)
	if err != nil {
		return nil, err
	}
	plain := binary.BigEndian.AppendUint32(nil, uint32(len(head))) //nolint:gosec // the whole is bounded below
	plain = append(append(plain, head...), r.snapshot...)
	nonce := make([]byte, a.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return nil, fmt.Errorf("draw a nonce: %w", err)
	}
	out := append([]byte{sealFormat, byte(len(p.keyID))}, p.keyID...) //nolint:gosec // place refuses a longer ID
	out = binary.BigEndian.AppendUint64(out, r.Version)
	out = append(out, nonce...)
	out = a.Seal(out, nonce, plain, s.bound(p, r.Version))
	if len(out) > p.bounds.maxBytes {
		return nil, errTooLarge
	}
	return out, nil
}

// errSealed says only that a record does not open: why is of use to nobody
// but an attacker.
var errSealed = errors.New("the sealed record does not open")

// open decrypts a sealed record.
func (s *store) open(ctx context.Context, p place, raw []byte) (*record, error) {
	if len(raw) < 2 || raw[0] != sealFormat {
		return nil, errSealed
	}
	id, rest := int(raw[1]), raw[2:]
	if len(rest) < id+8 {
		return nil, errSealed
	}
	key, err := s.keys.OpenKey(ctx, p.organization, p.app, string(rest[:id]))
	if err != nil {
		return nil, fmt.Errorf("open the session key: %w", err)
	}
	a, err := aead(key)
	if err != nil {
		return nil, err
	}
	version, rest := binary.BigEndian.Uint64(rest[id:]), rest[id+8:]
	if len(rest) < a.NonceSize() {
		return nil, errSealed
	}
	plain, err := a.Open(nil, rest[:a.NonceSize()], rest[a.NonceSize():], s.bound(p, version))
	if err != nil || len(plain) < 4 {
		return nil, errSealed
	}
	head := int(binary.BigEndian.Uint32(plain))
	if len(plain)-4 < head {
		return nil, errSealed
	}
	r := &record{}
	if err := json.Unmarshal(plain[4:4+head], r); err != nil {
		// The JSON error would quote the state.
		return nil, errSealed
	}
	r.snapshot = plain[4+head:]
	return r, nil
}
