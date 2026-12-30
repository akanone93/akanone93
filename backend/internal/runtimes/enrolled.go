// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/sha256"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Status says whether a runtime may call.
type Status string

// The statuses of a runtime.
const (
	StatusActive  Status = "active"
	StatusRevoked Status = "revoked"
)

// Enrolled is a runtime as an administrator sees it.
type Enrolled struct {
	ID     string
	Name   string
	Status Status
	// WorkloadIdentity is the URI or DNS name every certificate of the runtime
	// carries, or "" when its certificate's fingerprint identifies it.
	WorkloadIdentity string
	Scopes           []Scope
	// Keys are the key generations, the newest first.
	Keys          []KeyGeneration
	CreatedBy     string
	CreatedAt     time.Time
	RevokedBy     string
	RevokedReason string
	RevokedAt     time.Time
	// LastSeenAt is when the runtime last made a call, to the minute.
	LastSeenAt time.Time
}

// KeyGeneration is one pair of a runtime's keys. It holds public data only.
type KeyGeneration struct {
	Number int
	// Thumbprint names the proof key.
	Thumbprint string
	// Certificate is the SHA-256 of the client certificate it was enrolled
	// with.
	Certificate [sha256.Size]byte
	Backend     string
	CreatedAt   time.Time
	FirstUsedAt time.Time
	// RetiredAt is when the generation stops, or stopped, working; zero while
	// none has replaced it.
	RetiredAt time.Time

	proof     *ecdsa.PublicKey
	agreement *ecdh.PublicKey
}

// live reports whether calls may be signed with the generation.
func (k KeyGeneration) live(now time.Time) bool {
	return k.RetiredAt.IsZero() || now.Before(k.RetiredAt)
}

// enrolled reads what belongs to some rows, in their order.
func enrolled(ctx context.Context, q *dbgen.Queries, rows []dbgen.ServerRuntime) ([]Enrolled, error) {
	ids := make([]pgtype.UUID, len(rows))
	out := make([]Enrolled, len(rows))
	at := map[pgtype.UUID]int{}
	for i, r := range rows {
		ids[i], at[r.ID] = r.ID, i
		out[i] = Enrolled{
			ID: storage.ID(r.ID), Name: r.Name, Status: Status(r.Status), WorkloadIdentity: r.WorkloadIdentity,
			CreatedBy: r.CreatedBy, CreatedAt: storage.Time(r.CreatedAt), RevokedBy: r.RevokedBy, RevokedReason: r.RevokedReason,
			RevokedAt: storage.Time(r.RevokedAt), LastSeenAt: storage.Time(r.LastSeenAt),
		}
	}
	keys, err := q.ListServerRuntimeKeys(ctx, ids)
	if err != nil {
		return nil, fmt.Errorf("runtimes: read the keys: %w", err)
	}
	for _, r := range keys {
		k, err := generation(r)
		if err != nil {
			return nil, err
		}
		e := &out[at[r.RuntimeID]]
		e.Keys = append(e.Keys, k)
	}
	scopes, err := q.ListServerRuntimeScopes(ctx, ids)
	if err != nil {
		return nil, fmt.Errorf("runtimes: read the scopes: %w", err)
	}
	for _, r := range scopes {
		e := &out[at[r.RuntimeID]]
		e.Scopes = append(e.Scopes, Scope{OrganizationID: storage.ID(r.OrganizationID), AppID: storage.ID(r.AppID)})
	}
	return out, nil
}

// generation converts a row.
func generation(r dbgen.ServerRuntimeKey) (KeyGeneration, error) {
	k := KeyGeneration{
		Number: int(r.Generation), Thumbprint: r.ProofThumbprint, Backend: r.Backend,
		CreatedAt: storage.Time(r.CreatedAt), FirstUsedAt: storage.Time(r.FirstUsedAt), RetiredAt: storage.Time(r.RetiredAt),
	}
	copy(k.Certificate[:], r.CertificateSha256)
	var err error
	if k.proof, err = runtimeproof.ProofKey(r.ProofKey); err != nil {
		return KeyGeneration{}, fmt.Errorf("runtimes: a stored key: %w", err)
	}
	if k.agreement, err = ecdh.P256().NewPublicKey(r.AgreementKey); err != nil {
		return KeyGeneration{}, fmt.Errorf("runtimes: a stored key: %w", err)
	}
	return k, nil
}

// backends are where the keys lie that calls may be signed with.
func (e Enrolled) backends(now time.Time) []string {
	var out []string
	for _, k := range e.Keys {
		if k.live(now) && !slices.Contains(out, k.Backend) {
			out = append(out, k.Backend)
		}
	}
	return out
}
