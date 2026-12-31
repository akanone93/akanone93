// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package securegw

import (
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"strings"
	"sync/atomic"

	"github.com/nightCode42/plux3/backend/internal/confirm"
)

// maxPacks bounds the releases that one gateway serves at a time.
const maxPacks = 64

// packSignature is the file beside a pack: "<name>.json.sig".
type packSignature struct {
	KeyID     string `json:"keyid"`
	Algorithm string `json:"alg"`
	Signature string `json:"sig"`
}

// shelved is the packs in force and the words of all of them.
type shelved struct {
	packs   map[string]confirm.Pack
	secrets []string
}

// Shelf holds the text packs of the approved releases. The institution approves
// a release by putting its pack into the folder.
type Shelf struct {
	files fs.FS
	keys  map[string]ed25519.PublicKey
	most  int
	now   atomic.Pointer[shelved]
}

// NewShelf reads the packs of a folder. keys are the platform's keys by their
// ID, and most the largest pack in bytes.
func NewShelf(files fs.FS, keys map[string]ed25519.PublicKey, most int) (*Shelf, error) {
	s := &Shelf{files: files, keys: keys, most: most}
	return s, s.Reload()
}

// Reload reads the folder again. A folder with one faulty pack changes nothing:
// half of what the institution approved is not what it approved.
func (s *Shelf) Reload() error {
	names, err := fs.Glob(s.files, "*.json")
	if err != nil {
		return fmt.Errorf("securegw: read the text packs: %w", err)
	}
	if len(names) == 0 || len(names) > maxPacks {
		return fmt.Errorf("securegw: the folder holds %d text packs, not 1 to %d", len(names), maxPacks)
	}
	next := &shelved{packs: map[string]confirm.Pack{}}
	for _, name := range names {
		p, err := s.read(name)
		if err != nil {
			return fmt.Errorf("securegw: the text pack %s: %w", path.Base(name), err)
		}
		words := p.Secrets()
		if len(words) == 0 {
			return fmt.Errorf("securegw: the text pack %s names no word for a secret, so no page could be checked", path.Base(name))
		}
		next.packs[p.Release] = p
		next.secrets = append(next.secrets, words...)
	}
	s.now.Store(next)
	return nil
}

func (s *Shelf) read(name string) (confirm.Pack, error) {
	data, err := fs.ReadFile(s.files, name)
	if err != nil {
		return confirm.Pack{}, errors.New("cannot be read")
	}
	raw, err := fs.ReadFile(s.files, name+".sig")
	if err != nil {
		return confirm.Pack{}, errors.New("has no signature beside it")
	}
	if len(data) > s.most || !s.signed(data, raw) {
		return confirm.Pack{}, errors.New("is too large or not signed by the platform")
	}
	return confirm.ParsePack(data, s.most) //nolint:wrapcheck // wrapped by Reload
}

func (s *Shelf) signed(data, raw []byte) bool {
	var sig packSignature
	if json.Unmarshal(raw, &sig) != nil || sig.Algorithm != "ed25519" {
		return false
	}
	key, ok := s.keys[sig.KeyID]
	bytes, err := base64.StdEncoding.Strict().DecodeString(strings.TrimSpace(sig.Signature))
	return ok && err == nil && len(key) == ed25519.PublicKeySize && ed25519.Verify(key, confirm.SignedPack(data), bytes)
}

func (s *Shelf) pack(release string) (confirm.Pack, bool) {
	p, ok := s.now.Load().packs[release]
	return p, ok
}

// asks reports whether an ordinary page names a secret in any language of any
// release.
func (s *Shelf) asks(page string) bool { return confirm.AsksSecret(page, s.now.Load().secrets) }
