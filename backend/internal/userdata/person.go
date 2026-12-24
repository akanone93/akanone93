// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/hkdf"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/storage"
)

const (
	// keySize is the size of a data key, of a hash and of AES-256.
	keySize = 32
	// sealLabel and hashLabel separate the keys derived from a data key.
	sealLabel = "plux/user-data/v1"
	hashLabel = "plux/user-data-hash/v1"
	// sealFormat is the first byte of a sealed record.
	sealFormat = 1
	// lockBuckets is how many locks the people of an app share.
	lockBuckets = 1 << 20
)

// errSealed says that a record is not what this package wrote at its place.
var errSealed = errors.New("userdata: a record does not open under the key it names")

// Key is a data key of an app: 32 random bytes, and the ID its records name.
type Key struct {
	ID     string
	Secret []byte
}

// person is somebody under one data key: their hash, and the keys that hash
// and seal what they keep.
type person struct {
	keyID   pgtype.UUID
	app     pgtype.UUID
	user    string
	hash    []byte
	hashKey []byte
	seal    cipher.AEAD
}

// newPerson derives the keys of a user of an app.
func newPerson(k Key, app pgtype.UUID, user string) (*person, error) {
	if len(k.Secret) != keySize {
		return nil, fmt.Errorf("userdata: a data key has %d bytes, not %d", len(k.Secret), keySize)
	}
	id, err := storage.UUID(k.ID)
	if err != nil {
		return nil, fmt.Errorf("userdata: the ID of a data key: %w", err)
	}
	p := &person{keyID: id, app: app, user: user}
	if p.hashKey, err = hkdf.Key(sha256.New, k.Secret, nil, hashLabel, keySize); err != nil {
		return nil, fmt.Errorf("userdata: derive the hash key: %w", err)
	}
	p.hash = p.mac("user", app.Bytes[:], []byte(user))
	// One key per person: random nonces are safe for 2^32 records under one
	// key, which a whole app could reach and a person never does.
	sealing, err := hkdf.Key(sha256.New, k.Secret, p.hash, sealLabel, keySize)
	if err != nil {
		return nil, fmt.Errorf("userdata: derive the sealing key: %w", err)
	}
	block, err := aes.NewCipher(sealing)
	if err != nil {
		return nil, fmt.Errorf("userdata: %w", err)
	}
	if p.seal, err = cipher.NewGCMWithRandomNonce(block); err != nil {
		return nil, fmt.Errorf("userdata: %w", err)
	}
	return p, nil
}

// PersonHash is what the hosted store calls a user of an app under a data key,
// for another table that is to be found by the same person.
func PersonHash(k Key, app, user string) ([]byte, error) {
	id, err := storage.UUID(app)
	if err != nil {
		return nil, fmt.Errorf("userdata: %w", err)
	}
	p, err := newPerson(k, id, user)
	if err != nil {
		return nil, err
	}
	return p.hash, nil
}

// mac hashes parts for one purpose under the app's key.
func (p *person) mac(purpose string, parts ...[]byte) []byte {
	h := hmac.New(sha256.New, p.hashKey)
	h.Write(frame(append([][]byte{[]byte(purpose)}, parts...)...))
	return h.Sum(nil)
}

// keyHash stands for a record's key. It covers the person and the
// collection, so equal keys of two people do not show.
func (p *person) keyHash(collection, key string) []byte {
	return p.mac("key", p.hash, []byte(collection), []byte(key))
}

// pseudonym names the person in the records of data-subject requests. It is
// not the hash of the rows, which a person who comes back gets again.
func (p *person) pseudonym() []byte {
	return p.mac("subject", p.app.Bytes[:], []byte(p.user))
}

// place is where a record is stored.
type place struct {
	environment pgtype.UUID
	collection  string
	keyHash     []byte
	version     int64
}

// bind is what a record at a place is authenticated with.
func (p *person) bind(at place) []byte {
	version := binary.BigEndian.AppendUint64(nil, uint64(at.version)) //nolint:gosec // the same bits, read back the same way
	return frame(p.app.Bytes[:], at.environment.Bytes[:], p.hash, []byte(at.collection), at.keyHash, version)
}

// sealRecord seals a record's key and value for its place.
func (p *person) sealRecord(at place, key string, value []byte) []byte {
	plain := append(frame([]byte(key)), value...)
	return p.seal.Seal([]byte{sealFormat}, nil, plain, p.bind(at)) //nolint:gosec // the cipher makes a random nonce itself; the constant is the format byte
}

// openRecord opens what sealRecord sealed for the same place.
func (p *person) openRecord(at place, sealed []byte) (key string, value []byte, err error) {
	if len(sealed) == 0 || sealed[0] != sealFormat {
		return "", nil, errSealed
	}
	plain, err := p.seal.Open(nil, nil, sealed[1:], p.bind(at))
	if err != nil || len(plain) < 4 {
		return "", nil, errSealed
	}
	n, rest := int64(binary.BigEndian.Uint32(plain)), plain[4:]
	if int64(len(rest)) < n {
		return "", nil, errSealed
	}
	return string(rest[:n]), rest[n:], nil
}

// frame joins parts, each after its length, so that no two lists of parts
// give the same bytes.
func frame(parts ...[]byte) []byte {
	var out []byte
	for _, part := range parts {
		out = binary.BigEndian.AppendUint32(out, uint32(len(part))) //nolint:gosec // a part is far below 4 GiB
		out = append(out, part...)
	}
	return out
}

// lockOf is the database lock of a person's records. It uses none of the
// app's keys, because two writers may disagree about which one is current,
// just after a rotation. Anyone who may look at the locks of the database
// sees it, so many people share each lock and it points to none of them.
func lockOf(app pgtype.UUID, user string) int64 {
	forApp := sha256.Sum256(frame([]byte("plux.user-data"), app.Bytes[:]))
	forUser := sha256.Sum256(frame([]byte("plux.user-data"), app.Bytes[:], []byte(user)))
	bucket := binary.BigEndian.Uint64(forUser[:]) % lockBuckets
	return int64(binary.BigEndian.Uint64(forApp[:])/lockBuckets*lockBuckets + bucket) //nolint:gosec // any 64 bits are a lock
}
