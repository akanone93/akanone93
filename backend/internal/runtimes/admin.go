// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// overlap is how long the keys before a rotation still work when the new ones
// are not used, so that the instances of a runtime can be replaced in turn.
const overlap = 24 * time.Hour

// maxReason bounds the text of a revocation; it keeps a list readable and is
// not a capacity limit.
const maxReason = 500

var nameForm = regexp.MustCompile(`^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$`)

// EnrolParams are what an administrator enrols a runtime with.
type EnrolParams struct {
	// Request is what the role logged (runtimeproof.NewEnrolment).
	Request string
	// Name is how people call the runtime; it is unique for good.
	Name string
	// WorkloadIdentity is one of the names of the request's certificate, by
	// which renewed certificates are recognised. With "" the runtime calls
	// with that one certificate only.
	WorkloadIdentity string
	Scopes           []Scope
}

// Enrol lets a runtime serve the apps in its scopes (USSD-031).
func (s *Service) Enrol(ctx context.Context, p auth.Principal, in EnrolParams) (Enrolled, error) {
	if err := administrator(p); err != nil {
		return Enrolled{}, err
	}
	if !nameForm.MatchString(in.Name) {
		return Enrolled{}, plxerr.New(plxerr.InvalidFormat, "the name is 1 to 64 lower-case letters, digits and hyphens")
	}
	request, err := parseRequest(in.Request, in.WorkloadIdentity)
	if err != nil {
		return Enrolled{}, err
	}
	scopes, err := normalise(in.Scopes)
	if err != nil {
		return Enrolled{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Enrolled{}, fmt.Errorf("runtimes: %w", err)
	}
	return s.administer(ctx, id, func(ctx context.Context, tx pgx.Tx) error {
		if err := s.checkScopes(ctx, tx, scopes, []string{request.Backend}); err != nil {
			return err
		}
		if err := s.checkRoom(ctx, tx); err != nil {
			return err
		}
		q := dbgen.New(tx)
		row, err := q.InsertServerRuntime(ctx, dbgen.InsertServerRuntimeParams{
			ID: storage.MustUUID(id), Name: in.Name, WorkloadIdentity: in.WorkloadIdentity,
			CreatedBy: p.Actor().Display, CreatedAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return storeFailure(err)
		}
		if err := s.insertKey(ctx, q, row.ID, 1, request); err != nil {
			return err
		}
		if err := insertScopes(ctx, q, row.ID, scopes); err != nil {
			return err
		}
		return s.auditRuntime(ctx, tx, p, audit.RuntimeEnrolled, id, fmt.Sprintf("%s, keys in %s, for %s", in.Name, request.Backend, describe(scopes)))
	})
}

// administer runs a change of a runtime and returns the runtime after it. This
// replica forgets what it knew, so the change holds here at once.
func (s *Service) administer(ctx context.Context, id string, f func(context.Context, pgx.Tx) error) (Enrolled, error) {
	uid, err := storage.UUID(id)
	if err != nil {
		return Enrolled{}, invalidID()
	}
	var out Enrolled
	err = s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		if err := f(ctx, tx); err != nil {
			return err
		}
		out, err = get(ctx, dbgen.New(tx), uid)
		return err
	})
	if err != nil {
		return Enrolled{}, err
	}
	s.forget(uid)
	return out, nil
}

// parseRequest reads an enrolment request and checks that its certificate
// carries the workload identity, when there is one.
func parseRequest(request, workloadIdentity string) (runtimeproof.Enrolment, error) {
	out, err := runtimeproof.ParseEnrolment(request)
	if err != nil {
		return out, err //nolint:wrapcheck // a domain error
	}
	if workloadIdentity != "" && !slices.Contains(out.IDs, workloadIdentity) {
		return out, plxerr.New(plxerr.InvalidFormat, "the workload identity is not a name of the request's certificate")
	}
	return out, nil
}

// normalise sorts scopes, drops repeated ones and those another one includes,
// and refuses identifiers that are none.
func normalise(scopes []Scope) ([]Scope, error) {
	if len(scopes) == 0 {
		return nil, plxerr.New(plxerr.InvalidStructure, "a runtime serves at least one app; to stop one, revoke it")
	}
	for _, c := range scopes {
		if _, err := storage.UUID(c.OrganizationID); err != nil {
			return nil, plxerr.New(plxerr.InvalidFormat, "a scope names an organisation by its identifier")
		}
		if _, err := storage.NullUUID(c.AppID); err != nil {
			return nil, plxerr.New(plxerr.InvalidFormat, "a scope names an app by its identifier")
		}
	}
	sorted := slices.Clone(scopes)
	// A scope of every app comes before those of single apps, so each scope
	// need only be compared with the last one kept.
	slices.SortFunc(sorted, func(a, b Scope) int {
		return strings.Compare(a.OrganizationID+a.AppID, b.OrganizationID+b.AppID)
	})
	out := sorted[:0]
	for _, c := range sorted {
		if len(out) == 0 || !out[len(out)-1].covers(c) {
			out = append(out, c)
		}
	}
	return out, nil
}

// checkRoom refuses a runtime beyond the number the installation allows.
func (s *Service) checkRoom(ctx context.Context, tx pgx.Tx) error {
	q := dbgen.New(tx)
	if err := q.LockServerRuntimes(ctx); err != nil {
		return fmt.Errorf("runtimes: lock the enrolments: %w", err)
	}
	have, err := q.CountActiveServerRuntimes(ctx)
	if err != nil {
		return fmt.Errorf("runtimes: count the runtimes: %w", err)
	}
	if allowed := s.o.Limits.Get(limits.UssdRuntimesPerInstallation); have >= allowed {
		return plxerr.New(plxerr.LimitExceeded, "the installation has %d server runtimes; ussd.runtimesPerInstallation allows %d", have, allowed)
	}
	return nil
}

// insertKey stores a key generation.
func (s *Service) insertKey(ctx context.Context, q *dbgen.Queries, id pgtype.UUID, number int32, request runtimeproof.Enrolment) error {
	point, err := runtimeproof.Point(request.Proof)
	if err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	err = q.InsertServerRuntimeKey(ctx, dbgen.InsertServerRuntimeKeyParams{
		RuntimeID: id, Generation: number, ProofThumbprint: request.Thumbprint, ProofKey: point,
		AgreementKey: request.Agreement.Bytes(), CertificateSha256: request.Certificate[:], Backend: request.Backend,
		CreatedAt: storage.Timestamp(s.now()),
	})
	if err != nil {
		return storeFailure(err)
	}
	return nil
}

// insertScopes stores what a runtime may serve.
func insertScopes(ctx context.Context, q *dbgen.Queries, id pgtype.UUID, scopes []Scope) error {
	for _, c := range scopes {
		app, err := storage.NullUUID(c.AppID)
		if err != nil {
			return fmt.Errorf("runtimes: %w", err)
		}
		if err := q.InsertServerRuntimeScope(ctx, dbgen.InsertServerRuntimeScopeParams{
			RuntimeID: id, OrganizationID: storage.MustUUID(c.OrganizationID), AppID: app,
		}); err != nil {
			return fmt.Errorf("runtimes: store a scope: %w", err)
		}
	}
	return nil
}

// storeFailure turns the violation of a unique column into the caller's
// refusal.
func storeFailure(err error) error {
	var pg *pgconn.PgError
	if errors.As(err, &pg) && pg.Code == "23505" {
		if pg.TableName == "server_runtime_keys" {
			return plxerr.New(plxerr.ResourceExists, "the proof key of the request was enrolled before; the runtime needs new keys")
		}
		return plxerr.New(plxerr.ResourceExists, "a server runtime has or had this name")
	}
	return fmt.Errorf("runtimes: store the runtime: %w", err)
}

// List returns a page of the runtimes, in the order they were enrolled.
func (s *Service) List(ctx context.Context, p auth.Principal, after storage.Cursor, size int32) ([]Enrolled, error) {
	if err := administrator(p); err != nil {
		return nil, err
	}
	var out []Enrolled
	err := s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		rows, err := q.ListServerRuntimes(ctx, dbgen.ListServerRuntimesParams{AfterID: after.AfterID(), PageSize: size})
		if err != nil {
			return fmt.Errorf("runtimes: list the runtimes: %w", err)
		}
		out, err = enrolled(ctx, q, rows)
		return err
	})
	return out, err
}

// Get returns a runtime.
func (s *Service) Get(ctx context.Context, p auth.Principal, id string) (Enrolled, error) {
	if err := administrator(p); err != nil {
		return Enrolled{}, err
	}
	uid, err := storage.UUID(id)
	if err != nil {
		return Enrolled{}, invalidID()
	}
	var out Enrolled
	err = s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		out, err = get(ctx, dbgen.New(tx), uid)
		return err
	})
	return out, err
}

// invalidID refuses an identifier that is not one.
func invalidID() error {
	return plxerr.New(plxerr.InvalidFormat, "the runtime identifier is not valid")
}

// get reads a runtime in a transaction.
func get(ctx context.Context, q *dbgen.Queries, id pgtype.UUID) (Enrolled, error) {
	row, err := q.GetServerRuntime(ctx, id)
	if err != nil {
		return Enrolled{}, readFailure(err)
	}
	out, err := enrolled(ctx, q, []dbgen.ServerRuntime{row})
	if err != nil {
		return Enrolled{}, err
	}
	return out[0], nil
}

// lockActive reads a runtime for a change, which only an active one takes.
func lockActive(ctx context.Context, tx pgx.Tx, id string) (pgtype.UUID, Enrolled, error) {
	uid, err := storage.UUID(id)
	if err != nil {
		return uid, Enrolled{}, invalidID()
	}
	q := dbgen.New(tx)
	row, err := q.LockServerRuntime(ctx, uid)
	if err != nil {
		return uid, Enrolled{}, readFailure(err)
	}
	if Status(row.Status) != StatusActive {
		return uid, Enrolled{}, plxerr.New(plxerr.RevisionConflict, "the server runtime is revoked, which is final; enrol another one")
	}
	out, err := enrolled(ctx, q, []dbgen.ServerRuntime{row})
	if err != nil {
		return uid, Enrolled{}, err
	}
	return uid, out[0], nil
}

// readFailure tells a missing runtime from a failing database.
func readFailure(err error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return plxerr.New(plxerr.ResourceNotFound, "no such server runtime")
	}
	return fmt.Errorf("runtimes: read the runtime: %w", err)
}

// SetScopes replaces what a runtime may serve. Only what it did not serve
// before is checked, so that a scope can be narrowed whatever the environments'
// settings are by now.
func (s *Service) SetScopes(ctx context.Context, p auth.Principal, id string, scopes []Scope) (Enrolled, error) {
	if err := administrator(p); err != nil {
		return Enrolled{}, err
	}
	scopes, err := normalise(scopes)
	if err != nil {
		return Enrolled{}, err
	}
	return s.administer(ctx, id, func(ctx context.Context, tx pgx.Tx) error {
		uid, was, err := lockActive(ctx, tx, id)
		if err != nil {
			return err
		}
		added := slices.DeleteFunc(slices.Clone(scopes), func(c Scope) bool {
			return slices.ContainsFunc(was.Scopes, func(old Scope) bool { return old.covers(c) })
		})
		if err := s.checkScopes(ctx, tx, added, was.backends(s.now())); err != nil {
			return err
		}
		q := dbgen.New(tx)
		if err := q.DeleteServerRuntimeScopes(ctx, uid); err != nil {
			return fmt.Errorf("runtimes: replace the scopes: %w", err)
		}
		if err := insertScopes(ctx, q, uid, scopes); err != nil {
			return err
		}
		return s.auditRuntime(ctx, tx, p, audit.RuntimeScopesSet, id, was.Name+" serves "+describe(scopes))
	})
}

// Rotate gives a runtime the keys and the certificate of a new enrolment
// request. The keys before stop working with the first call that uses the new
// ones, or a day from now when there is none.
func (s *Service) Rotate(ctx context.Context, p auth.Principal, id, request string) (Enrolled, error) {
	if err := administrator(p); err != nil {
		return Enrolled{}, err
	}
	return s.administer(ctx, id, func(ctx context.Context, tx pgx.Tx) error {
		uid, was, err := lockActive(ctx, tx, id)
		if err != nil {
			return err
		}
		parsed, err := parseRequest(request, was.WorkloadIdentity)
		if err != nil {
			return err
		}
		if err := s.checkScopes(ctx, tx, was.Scopes, []string{parsed.Backend}); err != nil {
			return err
		}
		q := dbgen.New(tx)
		number := int32(1)
		if len(was.Keys) > 0 {
			number = int32(was.Keys[0].Number) + 1 //nolint:gosec // G115: read from a column of this type
		}
		if err := s.insertKey(ctx, q, uid, number, parsed); err != nil {
			return err
		}
		if err := s.retire(ctx, q, uid, number, s.now().Add(overlap)); err != nil {
			return err
		}
		return s.auditRuntime(ctx, tx, p, audit.RuntimeRotated, id, fmt.Sprintf("%s, keys in %s, generation %d", was.Name, parsed.Backend, number))
	})
}

// retire lets the generations before one work until a time at most.
func (*Service) retire(ctx context.Context, q *dbgen.Queries, id pgtype.UUID, before int32, at time.Time) error {
	if err := q.RetireServerRuntimeKeys(ctx, dbgen.RetireServerRuntimeKeysParams{RuntimeID: id, RetiredAt: storage.Timestamp(at), Before: before}); err != nil {
		return fmt.Errorf("runtimes: retire the older keys: %w", err)
	}
	return nil
}

// Revoke ends a runtime for good. Every replica refuses its calls within five
// seconds.
func (s *Service) Revoke(ctx context.Context, p auth.Principal, id, reason string) (Enrolled, error) {
	if err := administrator(p); err != nil {
		return Enrolled{}, err
	}
	switch {
	case reason == "" || !utf8.ValidString(reason):
		return Enrolled{}, plxerr.New(plxerr.InvalidFormat, "a revocation needs a reason")
	case utf8.RuneCountInString(reason) > maxReason:
		return Enrolled{}, plxerr.New(plxerr.LimitExceeded, "the reason is at most %d characters", maxReason)
	}
	return s.administer(ctx, id, func(ctx context.Context, tx pgx.Tx) error {
		uid, was, err := lockActive(ctx, tx, id)
		if err != nil {
			return err
		}
		if err := dbgen.New(tx).RevokeServerRuntime(ctx, dbgen.RevokeServerRuntimeParams{
			ID: uid, RevokedAt: storage.Timestamp(s.now()), RevokedBy: p.Actor().Display, Reason: reason,
		}); err != nil {
			return fmt.Errorf("runtimes: revoke the runtime: %w", err)
		}
		return s.auditRuntime(ctx, tx, p, audit.RuntimeRevoked, id, was.Name)
	})
}
