// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package keyuse counts the signatures of each signing key and publishes
// them as signed records, so that an application's own watch notices when a
// key signs more than it should (SEC-145, ADR-0155).
//
// Invariants:
//
//   - Counting never fails or delays a signature.
//   - A count belongs to the minute in which it reaches the database, so a
//     record that was signed never becomes incomplete afterwards.
//   - Records have no gap: each covers the time since the one before it and
//     names that one's hash.
package keyuse

import (
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

const (
	recordType = "plux.signing.use.v1"
	// flushEvery is how long a count stays in the process.
	flushEvery = 10 * time.Second
	// retention is how long counts and records are kept.
	retention = 90 * 24 * time.Hour
	pageSize  = 500
)

// installation is the scope of the keys: they belong to no organisation.
var installation = storage.Tenant{Scope: storage.ScopeInstallation}

type use struct{ keyID, kind string }

// Counter counts signatures in one process.
type Counter struct {
	mu   sync.Mutex
	uses map[use]int64
}

// NewCounter returns an empty counter.
func NewCounter() *Counter { return &Counter{uses: map[use]int64{}} }

func (c *Counter) add(keyID, kind string, n int64) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.uses[use{keyID, kind}] += n
}

func (c *Counter) take() map[use]int64 {
	c.mu.Lock()
	defer c.mu.Unlock()
	out := c.uses
	c.uses = map[use]int64{}
	return out
}

type signer struct {
	signing.Signer
	c    *Counter
	kind func(keyRef string) string
}

// Signer counts what s signs; kind names what a key reference is for.
func (c *Counter) Signer(s signing.Signer, kind func(keyRef string) string) signing.Signer {
	return signer{s, c, kind}
}

func (s signer) Sign(ctx context.Context, keyRef string, message []byte) ([]byte, string, error) {
	sig, id, err := s.Signer.Sign(ctx, keyRef, message)
	if err == nil {
		s.c.add(id, s.kind(keyRef), 1)
	}
	return sig, id, err //nolint:wrapcheck // the signer's own error
}

type tokenSigner struct {
	signing.TokenSigner
	c *Counter
}

// TokenSigner counts the tokens s signs by the type in their header.
func (c *Counter) TokenSigner(s signing.TokenSigner) signing.TokenSigner { return tokenSigner{s, c} }

func (s tokenSigner) SignToken(ctx context.Context, class signing.TokenClass, input []byte) ([]byte, string, error) {
	sig, id, err := s.TokenSigner.SignToken(ctx, class, input)
	if err == nil {
		s.c.add(id, tokenKind(input), 1)
	}
	return sig, id, err //nolint:wrapcheck // the signer's own error
}

// tokenKind is the `typ` of a JWS signing input's header.
func tokenKind(input []byte) string {
	head, _, _ := strings.Cut(string(input), ".")
	raw, err := base64.RawURLEncoding.DecodeString(head)
	var h struct {
		Typ string `json:"typ"`
	}
	if err != nil || json.Unmarshal(raw, &h) != nil || h.Typ == "" {
		return "token"
	}
	return h.Typ
}

// Flush adds the counts to the database. What could not be written stays
// for the next time.
func (c *Counter) Flush(ctx context.Context, db *storage.DB) error {
	uses := c.take()
	if len(uses) == 0 {
		return nil
	}
	err := db.InTx(ctx, installation, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		for u, n := range uses {
			if err := q.AddSigningKeyUse(ctx, dbgen.AddSigningKeyUseParams{KeyID: u.keyID, Kind: u.kind, Uses: n}); err != nil {
				return err //nolint:wrapcheck // wrapped below
			}
		}
		return nil
	})
	if err != nil {
		for u, n := range uses {
			c.add(u.keyID, u.kind, n)
		}
		return fmt.Errorf("keyuse: %w", err)
	}
	return nil
}

// Run flushes the counts until ctx ends, and once more then.
func (c *Counter) Run(ctx context.Context, db *storage.DB, log *slog.Logger) {
	tick := time.NewTicker(flushEvery)
	defer tick.Stop()
	for {
		select {
		case <-tick.C:
			if err := c.Flush(ctx, db); err != nil && ctx.Err() == nil {
				log.WarnContext(ctx, "the use of signing keys could not be recorded", slog.Any("error", err))
			}
		case <-ctx.Done():
			last, cancel := context.WithTimeout(context.WithoutCancel(ctx), flushEvery/2)
			defer cancel()
			if err := c.Flush(last, db); err != nil {
				log.WarnContext(last, "the last use of signing keys could not be recorded", slog.Any("error", err))
			}
			return
		}
	}
}

// Record is a signed record of the use of all keys in a span of time.
type Record struct {
	Sequence  int64
	Signed    []byte
	Signature []byte
	KeyID     string
}

// Publisher signs and lists the records.
type Publisher struct {
	DB *storage.DB
	// Signer and Key sign the records; a process that only lists has none.
	Signer signing.Signer
	Key    string
}

// Publish signs a record of everything since the last one, up to the last
// full minute, also when no key was used: silence is a sign too.
func (p *Publisher) Publish(ctx context.Context, now time.Time) error {
	until := now.UTC().Truncate(time.Minute)
	err := p.DB.InTx(ctx, installation, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		from, sequence, previous := until.Add(-time.Minute), int64(1), ""
		last, err := q.LatestSigningKeyUseRecord(ctx)
		switch {
		case errors.Is(err, pgx.ErrNoRows):
		case err != nil:
			return err //nolint:wrapcheck // wrapped below
		default:
			sum := sha256.Sum256(last.Signed)
			from, sequence, previous = storage.Time(last.UntilTime).UTC(), last.Sequence+1, hex.EncodeToString(sum[:])
		}
		if !from.Before(until) {
			return nil
		}
		rows, err := q.SumSigningKeyUse(ctx, dbgen.SumSigningKeyUseParams{FromTime: storage.Timestamp(from), UntilTime: storage.Timestamp(until)})
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		keys := make([]any, len(rows))
		for i, r := range rows {
			keys[i] = map[string]any{"key_id": r.KeyID, "kind": r.Kind, "uses": strconv.FormatInt(r.Uses, 10)}
		}
		doc, err := jcs.Marshal(map[string]any{
			"type": recordType, "sequence": strconv.FormatInt(sequence, 10), "previous": previous,
			"from": from.Format(time.RFC3339), "until": until.Format(time.RFC3339), "keys": keys,
		})
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		sig, keyID, err := p.Signer.Sign(ctx, p.Key, doc)
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		// A second worker may have signed the same span: the first one counts.
		if _, err := q.InsertSigningKeyUseRecord(ctx, dbgen.InsertSigningKeyUseRecordParams{
			Sequence: sequence, UntilTime: storage.Timestamp(until), Signed: doc, Signature: sig, KeyID: keyID,
		}); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		old := storage.Timestamp(until.Add(-retention))
		if err := q.PurgeSigningKeyUse(ctx, old); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		return q.PurgeSigningKeyUseRecords(ctx, old) //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("keyuse: %w", err)
	}
	return nil
}

// List returns the records after a sequence number, oldest first.
func (p *Publisher) List(ctx context.Context, after int64) ([]Record, error) {
	var out []Record
	err := p.DB.InTx(ctx, installation, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListSigningKeyUseRecords(ctx, dbgen.ListSigningKeyUseRecordsParams{Sequence: after, Limit: pageSize})
		for _, r := range rows {
			out = append(out, Record{Sequence: r.Sequence, Signed: r.Signed, Signature: r.Signature, KeyID: r.KeyID})
		}
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return nil, fmt.Errorf("keyuse: %w", err)
	}
	return out, nil
}
