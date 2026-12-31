// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/hkdf"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

const (
	// indexKeySize is the size of the key of the index.
	indexKeySize = 32
	// identifierSize is how much of a hash makes an identifier.
	identifierSize = 16
)

// The labels of the two keys that come from the key of the index.
const (
	nameInfo = "plux/ussd-session-name/v1"
	sealInfo = "plux/ussd-session-entry/v1"
)

// entry says what a session of a gateway belongs to. What was dialled and
// typed is there as keyed hashes only.
type entry struct {
	// App is what the session opened; Menu is set instead while the person
	// has not chosen one.
	App  routing.AppRef `json:"app,omitzero"`
	Menu *menu          `json:"menu,omitempty"`
	// Answered is the last answer to the menu, until the app has one.
	Answered *answered `json:"answered,omitempty"`
	// Code is the short code, for the metrics.
	Code string `json:"code"`
	// Dial is the hash of the code and the sub-code.
	Dial []byte `json:"dial"`
	// Stepped says that the person has answered the app since the dial.
	Stepped bool `json:"stepped,omitempty"`
	// Number is the caller in E.164. Some gateways do not repeat it when they
	// report the end of a session, and the person is then to be told what was
	// left unfinished (USSD-019). It is why an entry is sealed.
	Number string `json:"number,omitempty"`
	// Start is the word of the institution's own gateway that the number has
	// dialled.
	Start string `json:"start,omitempty"`
	// Person is what was found out about the caller, sealed with a key of the
	// app by their identity.
	Person []byte `json:"person,omitempty"`
	// Ending names the person among those whose sessions were ended.
	Ending string `json:"ending,omitempty"`
	// Pushed is set for a session that the network began.
	Pushed *pushed `json:"pushed,omitempty"`
	// Seed makes the identifiers of the session. A gateway may use its own
	// again for the next one.
	Seed string `json:"seed,omitempty"`
	// Began is when the session was dialled or pushed, and Over says that its
	// end was recorded.
	Began time.Time `json:"began,omitzero"`
	Over  bool      `json:"over,omitempty"`
	// Chosen is what the person has chosen, as the telemetry needs it.
	Chosen textrt.Profile `json:"chosen,omitzero"`
	// ActedAt is when the person's last action was remembered for the pushes.
	ActedAt time.Time `json:"actedAt,omitzero"`
}

// String keeps the number out of every formatted value (SEC-092).
func (entry) String() string { return "an entry of the session index" }

// GoString keeps the same out of %#v.
func (e entry) GoString() string { return e.String() }

// index finds the entry of a session. Each of its failures is PLX-4501: a
// session whose app is not known is not guessed at (CHN-012).
type index struct {
	cache textchan.Cache
	// key names the sessions and seal closes their entries.
	key  []byte
	seal cipher.AEAD
}

// lifetimeOf is how long an entry is kept after the last event of its session.
func lifetimeOf(set limits.Set) time.Duration {
	return time.Duration(set.Get(limits.UssdSessionLifetime)) * time.Millisecond
}

// newIndex returns the index under a key.
func newIndex(cache textchan.Cache, key []byte) (index, error) {
	name, err := hkdf.Key(sha256.New, key, nil, nameInfo, indexKeySize)
	if err != nil {
		return index{}, fmt.Errorf("sessions: derive the key of the index: %w", err)
	}
	sealing, err := hkdf.Key(sha256.New, key, nil, sealInfo, indexKeySize)
	if err != nil {
		return index{}, fmt.Errorf("sessions: derive the key of the entries: %w", err)
	}
	block, err := aes.NewCipher(sealing)
	if err != nil {
		return index{}, fmt.Errorf("sessions: %w", err)
	}
	seal, err := cipher.NewGCM(block)
	if err != nil {
		return index{}, fmt.Errorf("sessions: %w", err)
	}
	return index{cache: cache, key: name, seal: seal}, nil
}

// mac is a keyed hash of the parts, each behind its length, so that no two
// lists of parts give the same bytes.
func (x index) mac(parts ...string) []byte {
	m := hmac.New(sha256.New, x.key)
	for _, part := range parts {
		m.Write(binary.BigEndian.AppendUint64(nil, uint64(len(part))))
		m.Write([]byte(part))
	}
	return m.Sum(nil)
}

// identifier is one that is the same when a step is run again: an instance that
// died may have done half of it, and the institution must not do it twice
// (CHN-014).
func (x index) identifier(seed, session string, step uint64, what string) string {
	return hex.EncodeToString(x.mac("identifier", seed, session, strconv.FormatUint(step, 10), what)[:identifierSize])
}

// name is the key of a session in the cache.
func (x index) name(adapterID, session string) string {
	return "ussd-session:" + base64.RawURLEncoding.EncodeToString(x.mac("session", adapterID, session))
}

// errEntry says only that an entry does not open.
var errEntry = errors.New("the entry of the session does not open")

// load returns the entry of a session, or nil when there is none.
func (x index) load(ctx context.Context, name string) (*entry, error) {
	raw, ok, err := x.cache.Get(ctx, name)
	if err != nil {
		return nil, unavailable(err, "the app of the session could not be read")
	}
	if !ok {
		return nil, nil //nolint:nilnil // no entry
	}
	var e entry
	size := x.seal.NonceSize()
	if len(raw) < size {
		return nil, unavailable(errEntry, "the app of the session is not readable")
	}
	plain, err := x.seal.Open(nil, raw[:size], raw[size:], []byte(name))
	if err != nil || json.Unmarshal(plain, &e) != nil {
		return nil, unavailable(errEntry, "the app of the session is not readable")
	}
	return &e, nil
}

// save stores an entry for another lifetime of the session.
func (x index) save(ctx context.Context, name string, e *entry, lifetime time.Duration) error {
	sealed, err := x.sealed(name, e)
	if err != nil {
		return err
	}
	if err := x.cache.Set(ctx, name, sealed, lifetime); err != nil {
		return unavailable(err, "the app of the session could not be kept")
	}
	return nil
}

// create stores the entry of a new session. It is false when there is one:
// the same dial is being answered elsewhere.
func (x index) create(ctx context.Context, name string, e *entry, lifetime time.Duration) (bool, error) {
	sealed, err := x.sealed(name, e)
	if err != nil {
		return false, err
	}
	ok, err := x.cache.CompareAndSwap(ctx, name, nil, sealed, lifetime)
	if err != nil {
		return false, unavailable(err, "the app of the session could not be kept")
	}
	return ok, nil
}

func (x index) sealed(name string, e *entry) ([]byte, error) {
	plain, err := json.Marshal(e)
	if err != nil {
		return nil, unavailable(err, "the app of the session has no JSON form")
	}
	nonce := make([]byte, x.seal.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return nil, unavailable(err, "the entry of the session could not be sealed")
	}
	return x.seal.Seal(nonce, nonce, plain, []byte(name)), nil
}

// remove forgets a session. One that stays ends with its lifetime.
func (x index) remove(ctx context.Context, name string) { _ = x.cache.Delete(ctx, name) }

// unavailable is the refusal of a session whose place is not known.
func unavailable(err error, what string) error {
	return plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "%s", what)
}
