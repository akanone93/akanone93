// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"crypto/sha256"
	"crypto/x509"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

const (
	// knownFor is how long a call may be decided by what was read before. It
	// bounds how long a revocation takes to hold (USSD-031).
	knownFor = 5 * time.Second
	// seenEvery is how often the time a runtime was last seen is stored.
	seenEvery = time.Minute
	// replayFor is how long a proof's identifier is remembered: for as long as
	// the proof can be valid, and a second for a clock that is set back.
	replayFor = 2*runtimeproof.Window + time.Second
)

// known is a runtime as this replica last read it.
type known struct {
	runtime Enrolled
	until   time.Time
	// seen is when it was last recorded that the runtime was seen.
	seen time.Time
}

// refuse logs why a call is refused and returns the one text of a refusal. The
// cause is a constant; it never holds anything the caller sent.
func (s *Service) refuse(ctx context.Context, id, cause string) error {
	s.log.WarnContext(ctx, "a server runtime was refused", slog.String("runtime", id), slog.String("cause", cause))
	return plxerr.New(plxerr.ServerRuntimeRefused, "the server runtime is not enrolled for this call")
}

// Authenticate identifies the runtime that makes a call (USSD-031). cert is the
// client certificate the connection's handshake has verified, proof the value
// of the header runtimeproof.Header, and procedure the full name of the RPC.
//
// Every refusal is PLX-6309 with one text. Another error means that the check
// could not be made: the database or the replay cache did not answer, and the
// caller may try again with a new proof. The replay check fails closed
// whatever the devices' setting is: a runtime keeps serving what it has.
func (s *Service) Authenticate(ctx context.Context, runtimeID string, cert *x509.Certificate, proof, procedure string) (Runtime, error) {
	return s.authenticate(ctx, runtimeID, cert, proof, runtimeproof.Expect{Procedure: procedure})
}

// AuthenticateBody is Authenticate for a call that acts for a person: its proof
// must also cover the message, given by the SHA-256 of the bytes that were
// received, so that nobody between the two roles can change what is asked for
// (USSD-022).
func (s *Service) AuthenticateBody(ctx context.Context, runtimeID string, cert *x509.Certificate, proof, procedure string, body [sha256.Size]byte) (Runtime, error) {
	return s.authenticate(ctx, runtimeID, cert, proof, runtimeproof.Expect{Procedure: procedure, BodyHash: body[:]})
}

// authenticate is both, for the call that is expected.
func (s *Service) authenticate(ctx context.Context, runtimeID string, cert *x509.Certificate, proof string, expect runtimeproof.Expect) (Runtime, error) {
	if s.o.Replay == nil {
		return Runtime{}, errors.New("runtimes: this process does not authenticate runtimes")
	}
	uid, err := storage.UUID(runtimeID)
	if err != nil {
		return Runtime{}, s.refuse(ctx, "", "its identifier is malformed")
	}
	id, now := storage.ID(uid), s.now()
	expect.RuntimeID = id
	e, err := s.lookUp(ctx, uid, now)
	if errors.Is(err, pgx.ErrNoRows) {
		return Runtime{}, s.refuse(ctx, id, "it is unknown")
	}
	if err != nil {
		return Runtime{}, err
	}
	key, claims, cause := check(e, cert, proof, expect, now)
	if cause != "" {
		return Runtime{}, s.refuse(ctx, id, cause)
	}
	if err := s.checkReplay(ctx, id, key.Thumbprint, claims.ID); err != nil {
		return Runtime{}, err
	}
	if key.FirstUsedAt.IsZero() {
		if err := s.firstUse(ctx, uid, key.Thumbprint, now); err != nil {
			return Runtime{}, err
		}
	}
	s.see(ctx, uid, now)
	return Runtime{
		ID: id, Name: e.Name, Scopes: slices.Clone(e.Scopes), Backend: key.Backend, Agreement: key.agreement, ProofKey: key.Thumbprint,
		Session: claims.Session,
	}, nil
}

// check decides on a call from what is known of the runtime. It returns the
// key the call is signed with, or why it is refused.
func check(e Enrolled, cert *x509.Certificate, proof string, expect runtimeproof.Expect, now time.Time) (KeyGeneration, runtimeproof.Claims, string) {
	refused := func(cause string) (KeyGeneration, runtimeproof.Claims, string) {
		return KeyGeneration{}, runtimeproof.Claims{}, cause
	}
	if e.Status != StatusActive {
		return refused("it is revoked")
	}
	kid, err := runtimeproof.KeyID(proof)
	if err != nil {
		return refused("its proof failed the check of the " + failedCheck(err))
	}
	i := slices.IndexFunc(e.Keys, func(k KeyGeneration) bool { return k.Thumbprint == kid })
	if i < 0 {
		return refused("its proof is of a key it was not enrolled with")
	}
	key := e.Keys[i]
	if !key.live(now) {
		return refused("its proof is of a retired key")
	}
	if !identifies(e, key, cert, now) {
		return refused("its certificate is not the enrolled one")
	}
	claims, err := runtimeproof.Verify(proof, key.proof, expect, now)
	if err != nil {
		return refused("its proof failed the check of the " + failedCheck(err))
	}
	return key, claims, ""
}

// failedCheck names what a proof failed.
func failedCheck(err error) string {
	var r *runtimeproof.Refusal
	if errors.As(err, &r) {
		return r.Check()
	}
	return "whole"
}

// identifies reports whether a certificate is the runtime's: it carries the
// workload identity, or is the very one the keys were enrolled with when there
// is none. A connection may outlive the certificate it began with, so the
// dates are read again.
func identifies(e Enrolled, key KeyGeneration, cert *x509.Certificate, now time.Time) bool {
	if cert == nil || now.Before(cert.NotBefore) || now.After(cert.NotAfter) {
		return false
	}
	if e.WorkloadIdentity != "" {
		return slices.Contains(runtimeproof.Identities(cert), e.WorkloadIdentity)
	}
	return runtimeproof.Fingerprint(cert) == key.Certificate
}

// checkReplay refuses a proof that was used before.
func (s *Service) checkReplay(ctx context.Context, id, thumbprint, proofID string) error {
	_, err := s.o.Replay.CheckWith(ctx, dpop.FailClosed, thumbprint, proofID, replayFor)
	if err == nil {
		return nil
	}
	if code, ok := plxerr.CodeOf(err); ok && code == plxerr.DPoPReplay {
		return s.refuse(ctx, id, "its proof was used before")
	}
	return fmt.Errorf("runtimes: %w", err)
}

// lookUp returns a runtime as it was at most knownFor ago, or pgx.ErrNoRows.
func (s *Service) lookUp(ctx context.Context, id pgtype.UUID, now time.Time) (Enrolled, error) {
	s.mu.Lock()
	k, ok := s.known[id]
	s.mu.Unlock()
	if ok && now.Before(k.until) {
		return k.runtime, nil
	}
	var e Enrolled
	err := s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, err := q.GetServerRuntime(ctx, id)
		if err != nil {
			return fmt.Errorf("runtimes: read the runtime: %w", err)
		}
		all, err := enrolled(ctx, q, []dbgen.ServerRuntime{row})
		if err != nil {
			return err
		}
		e = all[0]
		return nil
	})
	if err != nil {
		return Enrolled{}, err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for other, k := range s.known {
		if !now.Before(k.until) {
			delete(s.known, other)
		}
	}
	s.known[id] = known{runtime: e, until: now.Add(knownFor), seen: e.LastSeenAt}
	return e, nil
}

// forget drops what this replica knows of a runtime, so that a change made
// here holds here at once.
func (s *Service) forget(id pgtype.UUID) {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.known, id)
}

// firstUse records that a key generation is in use, which retires the ones
// before it. It decides by what is stored now and not by what this replica
// remembers, so that a runtime revoked a moment ago cannot retire keys.
func (s *Service) firstUse(ctx context.Context, id pgtype.UUID, thumbprint string, now time.Time) error {
	err := s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, err := q.LockServerRuntime(ctx, id)
		if err != nil {
			return fmt.Errorf("runtimes: lock the runtime: %w", err)
		}
		all, err := enrolled(ctx, q, []dbgen.ServerRuntime{row})
		if err != nil {
			return err
		}
		i := slices.IndexFunc(all[0].Keys, func(k KeyGeneration) bool { return k.Thumbprint == thumbprint && k.live(now) })
		if all[0].Status != StatusActive || i < 0 {
			return s.refuse(ctx, all[0].ID, "it was revoked, or its key retired, during the call")
		}
		number := int32(all[0].Keys[i].Number) //nolint:gosec // G115: read from a column of this type
		if err := q.UseServerRuntimeKey(ctx, dbgen.UseServerRuntimeKeyParams{RuntimeID: id, Generation: number, FirstUsedAt: storage.Timestamp(now)}); err != nil {
			return fmt.Errorf("runtimes: record the use of a key: %w", err)
		}
		return s.retire(ctx, q, id, number, now)
	})
	s.forget(id)
	return err
}

// see records that a runtime made a call, once a minute at most. The time is
// there for people to read, so a failure to store it does not fail the call.
func (s *Service) see(ctx context.Context, id pgtype.UUID, now time.Time) {
	s.mu.Lock()
	k, ok := s.known[id]
	if ok && now.Sub(k.seen) < seenEvery {
		s.mu.Unlock()
		return
	}
	if ok {
		k.seen = now
		s.known[id] = k
	}
	s.mu.Unlock()
	err := s.inInstallation(ctx, func(ctx context.Context, tx pgx.Tx) error {
		return dbgen.New(tx).SeeServerRuntime(ctx, dbgen.SeeServerRuntimeParams{ //nolint:wrapcheck // logged below
			ID: id, SeenAt: storage.Timestamp(now), UnlessSince: storage.Timestamp(now.Add(-seenEvery)),
		})
	})
	if err != nil {
		s.log.WarnContext(ctx, "the time a server runtime was last seen was not stored", slog.String("runtime", storage.ID(id)), slog.Any("error", err))
	}
}
