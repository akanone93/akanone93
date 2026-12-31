// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package inapp

import (
	"context"
	"crypto/hmac"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Waiting is what a device learns when it asks what waits for its person.
type Waiting struct {
	// Asked says that the app asks for approvals at all. A device whose app does
	// not has nothing to do.
	Asked bool
	// ProofRequired says that the device has to prove who is signed in, with an
	// exchange for gateway.ApprovalAudience, before it learns more. It is the
	// same whether or not something waits.
	ProofRequired bool
	// Request is the open request of the person, if there is one.
	Request *Request
}

// Request is an open request as the person's device sees it.
type Request struct {
	ID                    string
	DataSource, Operation string
	// Challenge and Summary are what the device signs (gateway.SigningInput);
	// the summary is what it shows.
	Challenge, Summary []byte
	ExpiresAt          time.Time
}

// String hides the request, which says what the person pays (SEC-092).
func (Request) String() string { return redacted }

// GoString hides it from %#v.
func (Request) GoString() string { return redacted }

// MarshalJSON hides it from JSON.
func (Request) MarshalJSON() ([]byte, error) { return []byte(`"` + redacted + `"`), nil }

// asks says whether the app asks for approvals: it is served on a text channel
// and a session of it asked not long ago.
func (s *Service) asks(ctx context.Context, q *dbgen.Queries, app, env pgtype.UUID) (bool, error) {
	use, err := q.InAppUse(ctx, dbgen.InAppUseParams{AppID: app, EnvironmentID: env, Since: storage.Timestamp(s.o.Now().Add(-linkLife))})
	if err != nil {
		return false, fmt.Errorf("inapp: read whether the app asks: %w", err)
	}
	return use.Served && use.Asked, nil
}

// SignedIn keeps who is signed in on a device, as an exchange of their token for
// gateway.ApprovalAudience proved it, until the token it was exchanged for ends.
// It replaces who was signed in before. Nothing is kept for an app that asks for
// no approvals.
func (s *Service) SignedIn(ctx context.Context, d device.Identity, person string, until time.Time) error {
	if person == "" {
		return plxerr.New(plxerr.UserTokenInvalid, "the token names nobody")
	}
	return s.inOrg(ctx, d.OrganizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		app, env := storage.MustUUID(d.AppID), storage.MustUUID(d.EnvironmentID)
		asks, err := s.asks(ctx, q, app, env)
		if err != nil {
			return err
		}
		if !asks {
			return plxerr.New(plxerr.PreconditionFailed, "the app asks for no approvals")
		}
		if _, err := eligible(ctx, q, d); err != nil {
			return err
		}
		hash, err := PersonHash(ctx, q, s.o.Crypter, d.AppID, person)
		if err != nil {
			return err
		}
		if err := q.PutDeviceEndUser(ctx, dbgen.PutDeviceEndUserParams{
			DeviceID: storage.MustUUID(d.DeviceID), OrganizationID: storage.MustUUID(d.OrganizationID), AppID: app, EnvironmentID: env,
			PersonHash: hash, ProvenUntil: storage.Timestamp(until),
		}); err != nil {
			return fmt.Errorf("inapp: keep who is signed in: %w", err)
		}
		return nil
	})
}

// SignedOut forgets who was signed in on a device. The device sees no request
// from then on, whatever tokens it still has.
func (s *Service) SignedOut(ctx context.Context, d device.Identity) error {
	return s.inOrg(ctx, d.OrganizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		if _, err := q.DeleteDeviceEndUser(ctx, storage.MustUUID(d.DeviceID)); err != nil {
			return fmt.Errorf("inapp: forget who was signed in: %w", err)
		}
		return nil
	})
}

// eligible refuses a device that may answer for nobody: one that was revoked, is
// below AL2 or has no SCA key. The level has to be that of the token as well as
// that of the device now, because a token outlives a fall of the level.
func eligible(ctx context.Context, q *dbgen.Queries, d device.Identity) (dbgen.GetInAppDeviceRow, error) {
	row, err := q.GetInAppDevice(ctx, storage.MustUUID(d.DeviceID))
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return row, fmt.Errorf("inapp: read the device: %w", err)
	}
	least := gateway.AssuranceRank(Assurance)
	switch {
	case err != nil || storage.ID(row.AppID) != d.AppID || storage.ID(row.EnvironmentID) != d.EnvironmentID || row.Revoked:
		return row, plxerr.New(plxerr.DeviceRevoked, "the device may not approve anything")
	case gateway.AssuranceRank(d.Assurance) < least || gateway.AssuranceRank(row.AssuranceLevel) < least:
		return row, plxerr.New(plxerr.AssuranceInsufficient, "an approval needs assurance level %s", Assurance)
	case !row.Enrolled:
		return row, plxerr.New(plxerr.PreconditionFailed, "the device has no SCA key; enrol one first")
	}
	return row, nil
}

// person returns the hash of who is signed in on the device, or nil when that is
// not proven. The token has to verify, and to name the person the last exchange
// of the device proved: a token somebody signed out of is worth nothing.
func (s *Service) person(ctx context.Context, q *dbgen.Queries, d device.Identity, row dbgen.GetInAppDeviceRow, u *gateway.User) ([]byte, error) {
	if u == nil || row.PersonHash == nil || !row.ProvenUntil.Valid || !row.ProvenUntil.Time.After(s.o.Now()) {
		return nil, nil
	}
	hash, err := PersonHash(ctx, q, s.o.Crypter, d.AppID, u.Subject)
	if err != nil || hash == nil || !hmac.Equal(hash, row.PersonHash) {
		return nil, err
	}
	return hash, nil
}

// user verifies the token of a device. It is nil for one that proves nobody.
func (s *Service) user(ctx context.Context, d device.Identity, token string) (*gateway.User, error) {
	if token == "" {
		return nil, nil //nolint:nilnil // nobody is signed in
	}
	production, err := s.o.Production(ctx, d.EnvironmentID)
	if err != nil {
		return nil, fmt.Errorf("inapp: read the environment: %w", err)
	}
	u, err := s.o.Users.Verify(ctx, token, gateway.BoundTo{
		DeviceID: d.DeviceID, AppID: d.AppID, EnvironmentID: d.EnvironmentID, Upstream: gateway.ApprovalAudience, Production: production,
	})
	if err != nil {
		if code, _ := plxerr.CodeOf(err); code == plxerr.UserTokenInvalid {
			return nil, nil //nolint:nilnil // the device has to prove it again
		}
		return nil, err //nolint:wrapcheck // a domain error
	}
	return &u, nil
}

// Open returns what waits for the person signed in on a device. token is the Plux
// user token an exchange for gateway.ApprovalAudience gave the device, or empty.
func (s *Service) Open(ctx context.Context, d device.Identity, token string) (Waiting, error) {
	u, err := s.user(ctx, d, token)
	if err != nil {
		return Waiting{}, err
	}
	var out Waiting
	err = s.inOrg(ctx, d.OrganizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		app, env := storage.MustUUID(d.AppID), storage.MustUUID(d.EnvironmentID)
		var err error
		if out.Asked, err = s.asks(ctx, q, app, env); err != nil || !out.Asked {
			return err
		}
		row, err := eligible(ctx, q, d)
		if err != nil {
			return err
		}
		person, err := s.person(ctx, q, d, row, u)
		if err != nil {
			return err
		}
		if person == nil {
			out.ProofRequired = true
			return nil
		}
		out.Request, err = s.open(ctx, q, app, env, person)
		return err
	})
	if err != nil {
		return Waiting{}, err
	}
	return out, nil
}

// open reads the open request of a person; nil when there is none.
func (s *Service) open(ctx context.Context, q *dbgen.Queries, app, env pgtype.UUID, person []byte) (*Request, error) {
	row, err := q.OpenInAppApproval(ctx, dbgen.OpenInAppApprovalParams{AppID: app, EnvironmentID: env, PersonHash: person, Now: storage.Timestamp(s.o.Now())})
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, nil //nolint:nilnil // nothing waits
	}
	if err != nil {
		return nil, fmt.Errorf("inapp: read the request: %w", err)
	}
	id := storage.ID(row.ID)
	sealed, err := signing.DecodeSealed(row.Sealed)
	if err != nil {
		return nil, fmt.Errorf("inapp: the summary of a request: %w", err)
	}
	summary, err := signing.Open(ctx, s.o.Crypter, sealed, binding(storage.ID(app), storage.ID(env), id))
	if err != nil {
		return nil, fmt.Errorf("inapp: open the summary of a request: %w", err)
	}
	return &Request{
		ID: id, DataSource: row.DataSource, Operation: row.Operation, Challenge: row.Challenge, Summary: summary,
		ExpiresAt: row.ExpiresAt.Time.UTC(),
	}, nil
}

func unknownRequest() error {
	return plxerr.New(plxerr.SCAChallengeInvalid, "the request is unknown, has ended or was answered")
}

// Answer records what the person decided on their device. To approve, signature is
// that of the device's SCA key over gateway.SigningInput of the challenge and the
// summary. A request is answered once; a signature that does not verify ends it
// too, and the person has to dial again.
func (s *Service) Answer(ctx context.Context, d device.Identity, token, id string, approve bool, signature []byte) error {
	u, err := s.user(ctx, d, token)
	if err != nil {
		return err
	}
	if u == nil {
		return plxerr.New(plxerr.UserTokenInvalid, "nobody is proven to be signed in on the device")
	}
	if _, err := storage.UUID(id); err != nil {
		return unknownRequest()
	}
	key, err := s.o.Keys.SCAKey(ctx, d)
	if err != nil {
		return plxerr.New(plxerr.SCASignatureInvalid, "the device has no SCA key")
	}
	verified := false
	err = s.inOrg(ctx, d.OrganizationID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := eligible(ctx, q, d)
		if err != nil {
			return err
		}
		person, err := s.person(ctx, q, d, row, u)
		if err != nil {
			return err
		}
		if person == nil {
			return plxerr.New(plxerr.UserTokenInvalid, "nobody is proven to be signed in on the device")
		}
		r, err := s.open(ctx, q, storage.MustUUID(d.AppID), storage.MustUUID(d.EnvironmentID), person)
		if err != nil {
			return err
		}
		if r == nil || r.ID != id {
			return unknownRequest()
		}
		verified = approve && gateway.VerifySignature(key.Public, r.Challenge, r.Summary, signature)
		return s.settle(ctx, tx, q, d, person, r, approve, verified)
	})
	if err == nil && approve && !verified {
		// The transaction has ended the request; only now is the device told.
		err = plxerr.New(plxerr.SCASignatureInvalid, "the signature does not verify with the device's SCA key")
	}
	return err
}

// settle records the one answer of a request: approved with a signature that
// verified, and declined in every other case.
func (s *Service) settle(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, d device.Identity, person []byte, r *Request, approve, verified bool) error {
	state, action := stateDeclined, audit.InAppDeclined
	if verified {
		state, action = stateApproved, audit.InAppApproved
	}
	_, err := q.AnswerInAppApproval(ctx, dbgen.AnswerInAppApprovalParams{
		State: state, DeviceID: storage.MustUUID(d.DeviceID), ID: storage.MustUUID(r.ID),
		AppID: storage.MustUUID(d.AppID), EnvironmentID: storage.MustUUID(d.EnvironmentID), PersonHash: person, Now: storage.Timestamp(s.o.Now()),
	})
	if errors.Is(err, pgx.ErrNoRows) {
		return unknownRequest()
	}
	if err != nil {
		return fmt.Errorf("inapp: record the answer: %w", err)
	}
	detail := Action{DataSource: r.DataSource, Operation: r.Operation}.name()
	if approve && !verified {
		detail += ": the signature does not verify"
	}
	return s.record(ctx, tx, d.OrganizationID, deviceActor(d), action, r.ID, detail)
}
