// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package signing

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
)

// ErrKeyExists is returned by a Store that already holds a key.
var ErrKeyExists = errors.New("signing: a key is already stored")

// Store keeps the one wrapped key of a server runtime whose backend cannot
// agree on keys itself. It sees only wrapped bytes.
type Store interface {
	// Load returns the wrapped key, or ErrNoKey when none is stored yet.
	Load(ctx context.Context) ([]byte, error)
	// Save stores the first wrapped key. It never replaces one: when a key
	// is stored already, as when two instances start at once, it returns
	// ErrKeyExists.
	Save(ctx context.Context, wrapped []byte) error
}

// KeyFile is a Store in a file, readable by its owner only.
func KeyFile(path string) Store { return keyFile(path) }

// keyFile is the path of the wrapped key.
type keyFile string

// Load reads the file.
func (f keyFile) Load(context.Context) ([]byte, error) {
	data, err := os.ReadFile(string(f))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, ErrNoKey
	}
	if err != nil {
		return nil, fmt.Errorf("signing: read the wrapped runtime key: %w", err)
	}
	return data, nil
}

// Save creates the file.
func (f keyFile) Save(_ context.Context, wrapped []byte) error {
	return createKeyFile(string(f), wrapped)
}

// KeyValue is a Store over a wrapped key the configuration carries. It is
// read-only: with no value there is nowhere to keep a new key, so Load
// fails rather than starting one.
func KeyValue(wrapped []byte) Store { return keyValue(slices.Clone(wrapped)) }

// keyValue is the wrapped key.
type keyValue []byte

// Load returns the value.
func (v keyValue) Load(context.Context) ([]byte, error) {
	if len(v) == 0 {
		return nil, errors.New("signing: the wrapped runtime key in the configuration is empty")
	}
	return slices.Clone(v), nil
}

// Save refuses: a configured value cannot be changed from here.
func (keyValue) Save(context.Context, []byte) error { return ErrKeyExists }

// createKeyFile writes a new file of mode 0600, or returns ErrKeyExists.
// The content is written beside it and linked into place, so that another
// instance never reads half a key and never loses the race with one.
func createKeyFile(path string, data []byte) (err error) {
	tmp, err := os.CreateTemp(filepath.Dir(path), ".new-*") // CreateTemp uses mode 0600
	if err != nil {
		return fmt.Errorf("signing: create a key file: %w", err)
	}
	defer func() { _ = os.Remove(tmp.Name()) }()
	_, err = tmp.Write(data)
	if err == nil {
		err = tmp.Sync()
	}
	if closeErr := tmp.Close(); err == nil {
		err = closeErr
	}
	if err != nil {
		return fmt.Errorf("signing: write a key file: %w", err)
	}
	err = os.Link(tmp.Name(), path)
	if errors.Is(err, fs.ErrExist) {
		return ErrKeyExists
	}
	if err != nil {
		return fmt.Errorf("signing: store a key file: %w", err)
	}
	return nil
}
