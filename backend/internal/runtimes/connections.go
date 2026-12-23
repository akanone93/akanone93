// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"slices"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// Connection is a connection to an operator or an institution with its secrets
// opened.
type Connection struct {
	// Kind is how the audit log names the sort of connection, such as
	// "ussd_adapter".
	Kind string
	ID   string
	// OrganizationID owns the connection. AppID is the app it belongs to, or
	// "" when every app of the organisation uses it.
	OrganizationID, AppID string
	// Version is that of the configuration the secrets belong to.
	Version int64
	Secrets map[string]string
}

// SealedConnection is the secrets of a connection for one runtime.
type SealedConnection struct {
	Version int64
	// Key opens with the runtime's agreement key and bundle.ConnectionKeyInfo.
	Key bundle.WrappedKey
	// Nonce and Ciphertext are a JSON object from each secret's name to its
	// value, under that key with AES-256-GCM and bundle.ConnectionData.
	Nonce, Ciphertext []byte
}

// SealConnection seals the secrets of a connection for a runtime that serves
// its app, or for a connection of the whole organisation any of its apps
// (USSD-033). Every delivery is audited before the secrets leave.
func (s *Service) SealConnection(ctx context.Context, rt Runtime, c Connection) (SealedConnection, error) {
	if rt.Agreement == nil {
		return SealedConnection{}, errors.New("runtimes: the runtime was not authenticated")
	}
	served, err := s.environments(ctx, rt, c.OrganizationID)
	if err != nil {
		return SealedConnection{}, err
	}
	if !slices.ContainsFunc(served, func(e Environment) bool { return c.AppID == "" || c.AppID == e.AppID }) {
		return SealedConnection{}, s.refuse(ctx, rt.ID, "the connection is not in its scopes, or no environment there accepts the backend of its keys")
	}
	out, err := sealSecrets(rt, c)
	if err != nil {
		return SealedConnection{}, err
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: c.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		return s.audit(ctx, tx, audit.Entry{
			OrganizationID: c.OrganizationID, Actor: audit.Actor{Kind: actorRuntime, ID: rt.ID, Display: rt.Name},
			Action: audit.ConnectionSecretsDelivered, TargetKind: c.Kind, TargetID: c.ID, Detail: fmt.Sprintf("version %d", c.Version),
		})
	})
	if err != nil {
		return SealedConnection{}, err //nolint:wrapcheck // wrapped above
	}
	return out, nil
}

// sealSecrets seals under a key that is used once.
func sealSecrets(rt Runtime, c Connection) (SealedConnection, error) {
	key := make([]byte, bundle.ContentKeySize)
	defer clear(key)
	if _, err := rand.Read(key); err != nil {
		return SealedConnection{}, fmt.Errorf("runtimes: draw a key: %w", err)
	}
	block, err := aes.NewCipher(key)
	if err != nil {
		return SealedConnection{}, fmt.Errorf("runtimes: %w", err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		return SealedConnection{}, fmt.Errorf("runtimes: %w", err)
	}
	nonce := make([]byte, aead.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return SealedConnection{}, fmt.Errorf("runtimes: draw a nonce: %w", err)
	}
	if c.Secrets == nil {
		c.Secrets = map[string]string{}
	}
	plain, err := json.Marshal(c.Secrets)
	if err != nil {
		return SealedConnection{}, errors.New("runtimes: the secrets of a connection cannot be written")
	}
	defer clear(plain)
	wrapped, err := bundle.WrapContentKey(key, rt.Agreement, bundle.ConnectionKeyInfo(rt.ID, c.ID), nil)
	if err != nil {
		return SealedConnection{}, fmt.Errorf("runtimes: wrap the key of a connection: %w", err)
	}
	return SealedConnection{
		Version: c.Version, Key: wrapped, Nonce: nonce, Ciphertext: aead.Seal(nil, nonce, plain, bundle.ConnectionData(c.ID, c.Version)),
	}, nil
}
