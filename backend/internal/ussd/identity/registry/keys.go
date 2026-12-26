// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"bytes"
	"context"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

// KeyUse is what a key of the institution is for.
type KeyUse string

// The uses of a key. A key has one of them, because agreeing on a secret and
// signing with the same key weakens both.
const (
	// UsePIN is a key PINs are sealed to (USSD-021).
	UsePIN KeyUse = "pin"
	// UseApproval is a key the institution signs approvals with (USSD-027).
	UseApproval KeyUse = "approval"
)

// targetKey is the audit log's name for a key of the institution.
const targetKey = "institution_key"

// InstitutionKey is a public key of the institution.
type InstitutionKey struct {
	ID  string
	Use KeyUse
	// KeyID is the institution's own name for the key.
	KeyID string
	// PublicKey is the uncompressed P-256 point.
	PublicKey []byte
	NotBefore time.Time
	// RetiredAt is when the key stops being used, or zero.
	RetiredAt time.Time
	CreatedAt time.Time
}

// NewKey is a key to register.
type NewKey struct {
	Use   KeyUse
	KeyID string
	// PublicKey is the uncompressed P-256 point, 65 bytes.
	PublicKey []byte
	// NotBefore is when the key comes into use; zero is now.
	NotBefore time.Time
}

// keyOf converts a row.
func keyOf(k dbgen.InstitutionKey) InstitutionKey {
	return InstitutionKey{
		ID: storage.ID(k.ID), Use: KeyUse(k.KeyUse), KeyID: k.KeyID, PublicKey: k.PublicKey,
		NotBefore: storage.Time(k.NotBefore), RetiredAt: storage.Time(k.RetiredAt), CreatedAt: storage.Time(k.CreatedAt),
	}
}

// lasting reports whether a key is in use at a time and has no end yet.
func lasting(k dbgen.InstitutionKey, at time.Time) bool {
	return !k.RetiredAt.Valid && !k.NotBefore.Time.After(at)
}

// AddKey registers a public key of the institution for the auth delegate of
// an app. The keys before it stay valid until they are retired, so that what
// was sealed a moment ago still opens; new PINs are sealed to the newest key
// that is in use. It needs ussd.manage.
func (s *Service) AddKey(ctx context.Context, p auth.Principal, app AppTarget, in NewKey) (Delegate, error) {
	if err := p.AuthorizeEnvironment(auth.USSDManage, app.App, app.Environment); err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	if in.Use != UsePIN && in.Use != UseApproval {
		return Delegate{}, plxerr.New(plxerr.InvalidEnumValue, "the use of a key is %q or %q", UsePIN, UseApproval)
	}
	if err := checkText("the institution's name of a key", in.KeyID, maxName); err != nil {
		return Delegate{}, err
	}
	if _, err := pinenv.ParseRecipient(in.PublicKey); err != nil {
		return Delegate{}, plxerr.New(plxerr.InvalidFormat, "the public key is not an uncompressed point of P-256")
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	now := s.now()
	if in.NotBefore.IsZero() {
		in.NotBefore = now
	}
	return s.changeKeys(ctx, p, app, func(ctx context.Context, tx pgx.Tx, row dbgen.UssdDelegate, keys []dbgen.InstitutionKey) error {
		if slices.ContainsFunc(keys, func(k dbgen.InstitutionKey) bool { return bytes.Equal(k.PublicKey, in.PublicKey) }) {
			return plxerr.New(plxerr.ResourceExists, "the delegate has this key already")
		}
		_, err := dbgen.New(tx).InsertInstitutionKey(ctx, dbgen.InsertInstitutionKeyParams{
			ID: storage.MustUUID(id), OrganizationID: row.OrganizationID, DelegateID: row.ID, KeyUse: string(in.Use), KeyID: in.KeyID,
			PublicKey: in.PublicKey, NotBefore: storage.Timestamp(in.NotBefore), CreatedAt: storage.Timestamp(now), CreatedBy: p.Actor().Display,
		})
		if exists(err) {
			return plxerr.New(plxerr.ResourceExists, "the delegate has a key with this name")
		}
		if err != nil {
			return fmt.Errorf("registry: store the key: %w", err)
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDInstitutionKeyAdded, targetKey, id,
			fmt.Sprintf("%s key %s in %s from %s", in.Use, in.KeyID, app.Environment, in.NotBefore.UTC().Format(time.RFC3339)))
	})
}

// RetireKey ends the use of a key at a time; zero is now. An end that is set
// can be brought forward and not put off. The last lasting key of its use
// stays while the delegate is in service: without one no PIN could be
// verified. It needs ussd.manage.
func (s *Service) RetireKey(ctx context.Context, p auth.Principal, app AppTarget, keyID string, end time.Time) (Delegate, error) {
	if err := p.AuthorizeEnvironment(auth.USSDManage, app.App, app.Environment); err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	uid, err := storage.UUID(keyID)
	if err != nil {
		return Delegate{}, invalidID("key")
	}
	now := s.now()
	if end.Before(now) {
		end = now
	}
	return s.changeKeys(ctx, p, app, func(ctx context.Context, tx pgx.Tx, row dbgen.UssdDelegate, keys []dbgen.InstitutionKey) error {
		i := slices.IndexFunc(keys, func(k dbgen.InstitutionKey) bool { return k.ID == uid })
		if i < 0 {
			return plxerr.New(plxerr.ResourceNotFound, "no such key")
		}
		k := keys[i]
		if k.RetiredAt.Valid && !end.Before(k.RetiredAt.Time) {
			return plxerr.New(plxerr.PreconditionFailed, "the key is retired already, and its end can only be brought forward")
		}
		// Another key must cover the time from the end on without an end of its
		// own; else two retirements could leave a gap that neither shows.
		stays := func(other dbgen.InstitutionKey) bool {
			return other.ID != k.ID && other.KeyUse == k.KeyUse && lasting(other, end)
		}
		if row.Enabled && !slices.ContainsFunc(keys, stays) {
			return plxerr.New(plxerr.PreconditionFailed, "this is the last %s key of a delegate in service; add the next one first", k.KeyUse)
		}
		if _, err := dbgen.New(tx).RetireInstitutionKey(ctx, dbgen.RetireInstitutionKeyParams{ID: k.ID, RetiredAt: storage.Timestamp(end)}); err != nil {
			return fmt.Errorf("registry: retire the key: %w", err)
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDInstitutionKeyRetired, targetKey, keyID,
			fmt.Sprintf("%s key %s in %s at %s", k.KeyUse, k.KeyID, app.Environment, end.UTC().Format(time.RFC3339)))
	})
}

// changeKeys runs a change of the keys of an app's auth delegate, which is
// locked meanwhile, so that two retirements at once cannot take the last two
// keys. The change is one of the delegate too: its version grows.
func (s *Service) changeKeys(ctx context.Context, p auth.Principal, app AppTarget, change func(context.Context, pgx.Tx, dbgen.UssdDelegate, []dbgen.InstitutionKey) error) (Delegate, error) {
	var out Delegate
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		found, err := delegateOf(ctx, tx, app, PurposeAuth)
		if err != nil {
			return err
		}
		q := dbgen.New(tx)
		row, err := q.LockUssdDelegate(ctx, found.ID)
		if err != nil {
			return readFailure(err, noDelegate())
		}
		keys, err := q.ListInstitutionKeys(ctx, row.ID)
		if err != nil {
			return fmt.Errorf("registry: list the keys: %w", err)
		}
		if err := q.TouchUssdDelegate(ctx, dbgen.TouchUssdDelegateParams{ID: row.ID, At: storage.Timestamp(s.now()), By: p.Actor().Display}); err != nil {
			return fmt.Errorf("registry: store the delegate: %w", err)
		}
		if err := change(ctx, tx, row, keys); err != nil {
			return err
		}
		if row, err = q.LockUssdDelegate(ctx, row.ID); err != nil {
			return readFailure(err, noDelegate())
		}
		out, err = s.delegate(ctx, tx, app, row)
		return err
	})
	if err != nil {
		return Delegate{}, err
	}
	return out, nil
}
