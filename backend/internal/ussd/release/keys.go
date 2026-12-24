// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
)

// keyTTL is how long the keys of an app stay in memory without being asked
// for again.
const keyTTL = 10 * time.Minute

// unwrap opens a key that was wrapped for the runtime. The private key stays
// in the signing backend; only the agreed secret comes out of it, and is
// cleared here. The caller clears the key.
func unwrap(ctx context.Context, keys signing.RuntimeKeys, w *runtimepb.WrappedKey, info []byte) ([]byte, error) {
	peer, err := ecdh.P256().NewPublicKey(w.GetEphemeralPublicKey())
	if err != nil {
		return nil, plxerr.New(plxerr.ConfidentialKeyUnavailable, "the wrapped key names no valid public key")
	}
	public, err := keys.PublicKeys(ctx)
	if err != nil {
		return nil, fmt.Errorf("release: read the runtime's public keys: %w", err)
	}
	secret, err := keys.Agree(ctx, peer)
	if err != nil {
		return nil, fmt.Errorf("release: agree on a wrapping key: %w", err)
	}
	defer clear(secret)
	key, err := bundle.UnwrapWithSecret(bundle.WrappedKey{EphemeralPublicKey: w.GetEphemeralPublicKey(), Wrapped: w.GetWrapped()}, public.Agreement, secret, info)
	if err != nil {
		return nil, fmt.Errorf("release: %w", err)
	}
	return key, nil
}

// channelKey is one text-channel key of an app, split by purpose.
type channelKey struct {
	id                                         string
	created                                    time.Time
	session, number, records, messages, pushes []byte
}

func (k channelKey) clear() {
	clear(k.session)
	clear(k.number)
	clear(k.records)
	clear(k.messages)
	clear(k.pushes)
}

// appKeys are the keys of an app, the current one first.
type appKeys struct {
	keys  []channelKey
	until time.Time
}

func (a appKeys) clear() {
	for _, k := range a.keys {
		k.clear()
	}
}

// ChannelKeys gives the packages behind a text channel their keys. It is the
// Keys of internal/textchan and the source of the keys of hosted user data.
// The keys live in memory for ten minutes and are gone when the api role
// refuses the runtime. It is safe for concurrent use.
type ChannelKeys struct {
	client   *Client
	keys     signing.RuntimeKeys
	now      func() time.Time
	fetching flights[string, struct{}]

	mu   sync.Mutex
	apps map[string]appKeys
}

// NewChannelKeys returns the keys of the apps the client's runtime serves.
func NewChannelKeys(c *Client, keys signing.RuntimeKeys) (*ChannelKeys, error) {
	if c == nil || keys == nil {
		return nil, errors.New("release: the client and the runtime's keys are required")
	}
	k := &ChannelKeys{client: c, keys: keys, now: c.now, apps: map[string]appKeys{}}
	c.onRefusal(k.forget)
	return k, nil
}

// forget clears every key.
func (k *ChannelKeys) forget() {
	k.mu.Lock()
	defer k.mu.Unlock()
	for app, a := range k.apps {
		a.clear()
		delete(k.apps, app)
	}
}

// SessionKey returns the key the sessions of an app are sealed under now, and
// its ID.
func (k *ChannelKeys) SessionKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, func(c channelKey) []byte { return c.session })
}

// OpenKey returns the session key with an ID, which may be an older one.
func (k *ChannelKeys) OpenKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, func(c channelKey) []byte { return c.session })
}

// UserDataKey returns the key the hosted user data of an app is sealed under
// now, and its ID.
func (k *ChannelKeys) UserDataKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, func(c channelKey) []byte { return c.records })
}

// OpenUserDataKey returns the user-data key with an ID.
func (k *ChannelKeys) OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, func(c channelKey) []byte { return c.records })
}

// MessageKey returns the key the waiting messages of an app are sealed under
// now, and its ID.
func (k *ChannelKeys) MessageKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, func(c channelKey) []byte { return c.messages })
}

// OpenMessageKey returns the key of messages with an ID.
func (k *ChannelKeys) OpenMessageKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, func(c channelKey) []byte { return c.messages })
}

// PushKey returns the key the waiting pushes of an app are sealed under now,
// and its ID.
func (k *ChannelKeys) PushKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, func(c channelKey) []byte { return c.pushes })
}

// OpenPushKey returns the key of pushes with an ID.
func (k *ChannelKeys) OpenPushKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, func(c channelKey) []byte { return c.pushes })
}

// numberPattern is the form of a number in E.164. Two spellings of a number
// would be two people.
var numberPattern = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)

// NumberHash returns the pseudonym of a phone number in an app: a keyed hash
// that is the same in every session and that nobody without the key can
// compute or try numbers against. It is made with the app's first key, so that
// it does not change when the key is rotated.
func (k *ChannelKeys) NumberHash(ctx context.Context, organization, app, number string) (string, error) {
	if !numberPattern.MatchString(number) {
		return "", errors.New("release: the number is not in the form of E.164")
	}
	var out string
	err := k.with(ctx, organization, app, func(keys []channelKey) bool {
		first := keys[0]
		for _, c := range keys[1:] {
			if !c.created.After(first.created) {
				first = c
			}
		}
		m := hmac.New(sha256.New, first.number)
		_, _ = m.Write([]byte(number))
		out = hex.EncodeToString(m.Sum(nil))
		return true
	})
	return out, err
}

// UserHash returns what a rollout places a person by, Caller.UserHash, from a
// NumberHash or an end-user ID.
func UserHash(subject string) string {
	sum := sha256.Sum256([]byte(subject))
	return hex.EncodeToString(sum[:])
}

func (k *ChannelKeys) newest(ctx context.Context, organization, app string, part func(channelKey) []byte) (key []byte, id string, err error) {
	err = k.with(ctx, organization, app, func(keys []channelKey) bool {
		key, id = bytes.Clone(part(keys[0])), keys[0].id
		return true
	})
	return key, id, err
}

func (k *ChannelKeys) byID(ctx context.Context, organization, app, id string, part func(channelKey) []byte) ([]byte, error) {
	var key []byte
	find := func(keys []channelKey) bool {
		for _, c := range keys {
			if c.id == id {
				key = bytes.Clone(part(c))
				return true
			}
		}
		return false
	}
	return key, k.with(ctx, organization, app, find)
}

// with calls read with the keys of an app under the lock; read copies what it
// gives away. They are fetched when they are not in memory, and once more
// when read finds that they lack one: it may be newer than they are.
func (k *ChannelKeys) with(ctx context.Context, organization, app string, read func([]channelKey) bool) error {
	attempt := func() (known, done bool) {
		k.mu.Lock()
		defer k.mu.Unlock()
		a, ok := k.apps[app]
		if !ok || !k.now().Before(a.until) {
			return false, false
		}
		return true, read(a.keys)
	}
	if _, done := attempt(); done {
		return nil
	}
	if _, _, err := k.fetching.do(ctx, app, callTimeout, func(ctx context.Context) (struct{}, error) {
		return struct{}{}, k.fetch(ctx, organization, app)
	}); err != nil {
		return unavailable(err, "the text-channel keys of the app are not available")
	}
	switch known, done := attempt(); {
	case done:
		return nil
	case !known:
		return unavailable(ErrRefused, "the text-channel keys of the app are not available")
	}
	return plxerr.New(plxerr.TextSessionStateUnavailable, "the app has no text-channel key with this identifier")
}

// fetch gets the keys of an app and derives the ones that are used.
func (k *ChannelKeys) fetch(ctx context.Context, organization, app string) error {
	epoch, err := k.client.current()
	if err != nil {
		return err
	}
	if _, err := k.client.place(ctx, func(p place) bool { return p.app == app && p.organization == organization }); err != nil {
		return err
	}
	res, err := k.client.channelKeys(ctx, app)
	if err != nil {
		return err
	}
	if len(res.GetKeys()) == 0 {
		return errors.New("release: the api role gave no text-channel key")
	}
	a := appKeys{until: k.now().Add(keyTTL)}
	for _, sent := range res.GetKeys() {
		c, err := k.open(ctx, app, sent)
		if err != nil {
			a.clear()
			return err
		}
		a.keys = append(a.keys, c)
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	if !k.client.holds(epoch) {
		a.clear()
		return nil
	}
	// Keys nobody asked for lately do not stay until somebody does.
	for other, old := range k.apps {
		if other == app || !k.now().Before(old.until) {
			old.clear()
			delete(k.apps, other)
		}
	}
	k.apps[app] = a
	return nil
}

// open unwraps a key and splits it by purpose.
func (k *ChannelKeys) open(ctx context.Context, app string, sent *runtimepb.ChannelKey) (channelKey, error) {
	key, err := unwrap(ctx, k.keys, sent.GetKey(), bundle.ChannelKeyInfo(k.client.runtimeID, app, sent.GetId()))
	if err != nil {
		return channelKey{}, err
	}
	defer clear(key)
	c := channelKey{id: sent.GetId(), created: sent.GetCreatedAt().AsTime()}
	for _, d := range []struct {
		purpose textkeys.Purpose
		to      *[]byte
	}{
		{textkeys.Session, &c.session},
		{textkeys.NumberHash, &c.number},
		{textkeys.UserData, &c.records},
		{textkeys.Messages, &c.messages},
		{textkeys.Pushes, &c.pushes},
	} {
		if *d.to, err = textkeys.Derive(key, d.purpose); err != nil {
			c.clear()
			return channelKey{}, fmt.Errorf("release: %w", err)
		}
	}
	return c, nil
}

// ConnectionSecrets returns the secrets of a connection to an operator or an
// institution, by their names, and the version of the configuration they
// belong to. They are not kept here: the caller holds them inside the
// connection it builds.
func (k *ChannelKeys) ConnectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (secrets map[string]string, version int64, err error) {
	res, err := k.client.connectionSecrets(ctx, kind, id)
	if err != nil {
		return nil, 0, err
	}
	key, err := unwrap(ctx, k.keys, res.GetKey(), bundle.ConnectionKeyInfo(k.client.runtimeID, id))
	if err != nil {
		return nil, 0, err
	}
	defer clear(key)
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, 0, fmt.Errorf("release: %w", err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		return nil, 0, fmt.Errorf("release: %w", err)
	}
	if len(res.GetNonce()) != aead.NonceSize() {
		return nil, 0, unverified("the secrets of the connection have no valid nonce")
	}
	plain, err := aead.Open(nil, res.GetNonce(), res.GetCiphertext(), bundle.ConnectionData(id, res.GetVersion()))
	if err != nil {
		return nil, 0, unverified("the secrets of the connection do not open")
	}
	defer clear(plain)
	// A decoder's error may quote what it read.
	if err := json.Unmarshal(plain, &secrets); err != nil {
		return nil, 0, unverified("the secrets of the connection are not of the expected form")
	}
	return secrets, res.GetVersion(), nil
}
