// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Channel is a text channel an exception is for.
type Channel string

// ChannelUSSD is the one text channel there is.
const ChannelUSSD Channel = "ussd"

// Factor is something a session can have verified (ADR-0127).
type Factor string

// The factors.
const (
	// FactorSIM is the operator's number, with the SIM-swap rule satisfied.
	FactorSIM Factor = "sim"
	// FactorPIN is a PIN the institution verified.
	FactorPIN Factor = "pin"
	// FactorInApp is an approval in the registered app at AL2.
	FactorInApp Factor = "inapp"
)

// ExceptionState is how far an exception has come.
type ExceptionState string

// The states of an exception.
const (
	// StateRequested waits for somebody else's approval and permits nothing.
	StateRequested ExceptionState = "requested"
	StateActive    ExceptionState = "active"
	// StateRevoked was ended by a person, or never approved.
	StateRevoked ExceptionState = "revoked"
	StateExpired ExceptionState = "expired"
)

// targetException is the audit log's name for an exception.
const targetException = "ussd_exception"

// ExceptionRequest asks for an exception to the security profile.
type ExceptionRequest struct {
	App     AppTarget
	Channel Channel
	// Guards are the identifiers of what the exception opens; none means the
	// whole app.
	Guards []string
	// Factors are what a session must have verified, all of them.
	Factors []Factor
	// AcceptUnknownSIMSwap lets the sim factor count while the operator does
	// not say whether the SIM was swapped (USSD-024).
	AcceptUnknownSIMSwap bool
	Reason               string
	ExpiresAt            time.Time
}

// Exception is an exception and its life so far.
type Exception struct {
	ExceptionRequest

	ID    string
	State ExceptionState
	// ApprovalRequest is where the approval is given.
	ApprovalRequest string
	RequestedBy     string
	RequestedAt     time.Time
	// ApprovedBy names who approved it.
	ApprovedBy string
	ApprovedAt time.Time
	// EndedBy, EndedReason and EndedAt tell of a revoked or expired one.
	EndedBy, EndedReason string
	EndedAt              time.Time
	Version              int64
}

// noException refuses an exception the app does not have.
func noException() error { return plxerr.New(plxerr.ResourceNotFound, "no such USSD exception") }

// RequestException asks for an exception (USSD-026). It permits nothing until
// somebody else has approved it: the approval engine asks for one approver
// whatever the organisation's policies say, and for more where they do.
// Settle puts it in force then. It needs ussd.exceptions.request, and with it
// a fresh step-up.
func (s *Service) RequestException(ctx context.Context, p auth.Principal, in ExceptionRequest) (Exception, error) {
	if err := p.AuthorizeEnvironment(auth.USSDExceptionsRequest, in.App.App, in.App.Environment); err != nil {
		return Exception{}, fmt.Errorf("registry: %w", err)
	}
	in, err := s.checkRequest(in)
	if err != nil {
		return Exception{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Exception{}, fmt.Errorf("registry: %w", err)
	}
	var out Exception
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		where, err := find(ctx, tx, in.App)
		if err != nil {
			return err
		}
		if err := s.checkGuards(ctx, tx, in.App.App, in.Guards); err != nil {
			return err
		}
		if err := s.checkRoom(ctx, tx, p.OrganizationID, where); err != nil {
			return err
		}
		row := dbgen.UssdException{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), AppID: where.app, EnvironmentID: where.env.ID,
			Channel: string(in.Channel), Guards: in.Guards, Factors: texts(in.Factors), AcceptUnknownSimSwap: in.AcceptUnknownSIMSwap,
			Reason: in.Reason, ExpiresAt: storage.Timestamp(in.ExpiresAt),
		}
		request, err := s.askApproval(ctx, tx, row, where.env, p)
		if err != nil {
			return err
		}
		row, err = dbgen.New(tx).InsertUssdException(ctx, dbgen.InsertUssdExceptionParams{
			ID: row.ID, OrganizationID: row.OrganizationID, AppID: row.AppID, EnvironmentID: row.EnvironmentID, Channel: row.Channel,
			Guards: row.Guards, Factors: row.Factors, AcceptUnknownSimSwap: row.AcceptUnknownSimSwap, Reason: row.Reason, ExpiresAt: row.ExpiresAt,
			ApprovalRequestID: storage.MustUUID(request), RequestedBy: p.Actor().Display, RequestedAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return fmt.Errorf("registry: store the exception: %w", err)
		}
		out = exceptionOf(row, in.App.Environment)
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDExceptionRequested, targetException, id, exceptionDetail(out))
	})
	if err != nil {
		return Exception{}, err
	}
	return out, nil
}

// checkRequest checks the form of a request and brings its lists in order,
// so that the same exception always hashes the same.
func (s *Service) checkRequest(in ExceptionRequest) (ExceptionRequest, error) {
	refuse := func(format string, args ...any) (ExceptionRequest, error) {
		return ExceptionRequest{}, plxerr.New(plxerr.InvalidFormat, format, args...)
	}
	if in.Channel != ChannelUSSD {
		return ExceptionRequest{}, plxerr.New(plxerr.InvalidEnumValue, "the channel of an exception is %q", ChannelUSSD)
	}
	in.Factors = distinct(in.Factors)
	if len(in.Factors) == 0 {
		return refuse("an exception names the factors a session must have verified")
	}
	for _, f := range in.Factors {
		if f != FactorSIM && f != FactorPIN && f != FactorInApp {
			return ExceptionRequest{}, plxerr.New(plxerr.InvalidEnumValue, "a factor is %q, %q or %q", FactorSIM, FactorPIN, FactorInApp)
		}
	}
	if in.AcceptUnknownSIMSwap && !slices.Contains(in.Factors, FactorSIM) {
		return refuse("an unknown SIM swap can be accepted only with the factor %q", FactorSIM)
	}
	in.Guards = distinct(in.Guards)
	for _, g := range in.Guards {
		if _, err := storage.UUID(g); err != nil {
			return ExceptionRequest{}, invalidID("guard")
		}
	}
	in.Reason = strings.TrimSpace(in.Reason)
	if err := checkText("the reason of an exception", in.Reason, maxReason); err != nil {
		return ExceptionRequest{}, err
	}
	now := s.now()
	if in.ExpiresAt = in.ExpiresAt.UTC().Truncate(time.Microsecond); !in.ExpiresAt.After(now) || in.ExpiresAt.After(now.AddDate(1, 0, 0)) {
		return refuse("an exception ends within a year from now")
	}
	return in, nil
}

// distinct sorts a list and drops its repeats, leaving the caller's alone.
func distinct[T ~string](in []T) []T {
	out := append([]T{}, in...)
	slices.Sort(out)
	return slices.Compact(out)
}

// texts converts a list of a text type.
func texts[T ~string](in []T) []string {
	out := make([]string, len(in))
	for i, v := range in {
		out[i] = string(v)
	}
	return out
}

// checkRoom refuses an exception beyond the number an app may have open. It
// keeps the app's other requests waiting until the transaction ends.
func (s *Service) checkRoom(ctx context.Context, tx pgx.Tx, organizationID string, where place) error {
	app := storage.ID(where.app)
	set, err := s.o.Limits(ctx, tx, organizationID, app)
	if err != nil {
		return fmt.Errorf("registry: read the limits: %w", err)
	}
	q := dbgen.New(tx)
	if err := q.LockUssdExceptions(ctx, app); err != nil {
		return fmt.Errorf("registry: lock the exceptions: %w", err)
	}
	have, err := q.CountOpenUssdExceptions(ctx, dbgen.CountOpenUssdExceptionsParams{AppID: where.app, Now: storage.Timestamp(s.now())})
	if err != nil {
		return fmt.Errorf("registry: count the exceptions: %w", err)
	}
	if allowed := set.Get(limits.UssdExceptionsPerApp); have >= allowed {
		return plxerr.New(plxerr.LimitExceeded, "the app has %d open USSD exceptions; ussd.exceptionsPerApp allows %d", have, allowed)
	}
	return nil
}

// artifact is an exception as the approval engine sees it. Its hash covers
// everything the exception permits, so what takes effect is what was
// approved.
func artifact(row dbgen.UssdException, env dbgen.Environment) (approval.Artifact, error) {
	id := storage.ID(row.ID)
	content := struct {
		ID                   string   `json:"id"`
		Environment          string   `json:"environment"`
		Channel              string   `json:"channel"`
		Guards               []string `json:"guards"`
		Factors              []string `json:"factors"`
		AcceptUnknownSIMSwap bool     `json:"acceptUnknownSimSwap"`
		Reason               string   `json:"reason"`
		ExpiresAt            string   `json:"expiresAt"`
	}{id, env.Key, row.Channel, append([]string{}, row.Guards...), row.Factors, row.AcceptUnknownSimSwap, row.Reason, storage.Time(row.ExpiresAt).UTC().Format(time.RFC3339Nano)}
	hash, err := approval.HashJSON(content)
	if err != nil {
		return approval.Artifact{}, fmt.Errorf("registry: %w", err)
	}
	payload, err := json.Marshal(content)
	if err != nil {
		return approval.Artifact{}, fmt.Errorf("registry: %w", err)
	}
	covers := "the whole app"
	if n := len(row.Guards); n > 0 {
		covers = fmt.Sprintf("%d guards", n)
	}
	return approval.Artifact{
		Resource: schema.PolicyResourceSecurityConfiguration, OrganizationID: storage.ID(row.OrganizationID), AppID: storage.ID(row.AppID),
		Environment: approval.Environment{ID: storage.ID(env.ID), Key: env.Key, Production: env.Production},
		Action:      approval.ActionUSSDException, Subject: "ussdException:" + id, Hash: hash,
		Summary: fmt.Sprintf("a USSD exception for %s in %s with the factors %s until %s",
			covers, env.Key, strings.Join(row.Factors, ", "), storage.Time(row.ExpiresAt).UTC().Format(time.DateOnly)),
		Payload: payload,
	}, nil
}

// askApproval opens the approval request of a new exception and returns its
// identifier. An engine that asks for nothing is a fault, and the exception
// is refused: it must never take effect on one person's word.
func (s *Service) askApproval(ctx context.Context, tx pgx.Tx, row dbgen.UssdException, env dbgen.Environment, p auth.Principal) (string, error) {
	a, err := artifact(row, env)
	if err != nil {
		return "", err
	}
	a.Requester, a.RequesterUser = p.Actor(), p.UserID
	err = approval.Require(ctx, s.o.Approvals, tx, a)
	var refusal *plxerr.Error
	if errors.As(err, &refusal) && refusal.Code == plxerr.ApprovalRequired && refusal.Details["request"] != "" {
		return refusal.Details["request"], nil
	}
	if err != nil {
		return "", err //nolint:wrapcheck // a refusal for the caller, such as a change freeze
	}
	return "", errors.New("registry: the approval engine asked nobody about an exception")
}

// ListExceptions returns a page of the exceptions of an app, ended ones
// included, in the order they were requested. It needs ussd.view.
func (s *Service) ListExceptions(ctx context.Context, p auth.Principal, app AppTarget, after storage.Cursor, size int32) ([]Exception, error) {
	if err := p.AuthorizeEnvironment(auth.USSDView, app.App, app.Environment); err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	var out []Exception
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		where, err := find(ctx, tx, app)
		if err != nil {
			return err
		}
		rows, err := dbgen.New(tx).ListUssdExceptions(ctx, dbgen.ListUssdExceptionsParams{
			AppID: where.app, EnvironmentID: where.env.ID, AfterID: after.AfterID(), PageSize: size,
		})
		if err != nil {
			return fmt.Errorf("registry: list the exceptions: %w", err)
		}
		for _, r := range rows {
			e := exceptionOf(r, app.Environment)
			// Settle writes it down later; it permits nothing from its end on.
			if (e.State == StateActive || e.State == StateRequested) && !s.now().Before(e.ExpiresAt) {
				e.State = StateExpired
			}
			out = append(out, e)
		}
		return nil
	})
	return out, err
}

// RevokeException ends an exception, or withdraws one that waits for its
// approval. It needs no approval, because it only takes something away. It
// needs ussd.exceptions.request.
func (s *Service) RevokeException(ctx context.Context, p auth.Principal, app AppTarget, id, reason string) (Exception, error) {
	if err := p.AuthorizeEnvironment(auth.USSDExceptionsRequest, app.App, app.Environment); err != nil {
		return Exception{}, fmt.Errorf("registry: %w", err)
	}
	uid, err := storage.UUID(id)
	if err != nil {
		return Exception{}, invalidID("exception")
	}
	reason = strings.TrimSpace(reason)
	if err := checkText("the reason of a revocation", reason, maxReason); err != nil {
		return Exception{}, err
	}
	var out Exception
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		where, err := find(ctx, tx, app)
		if err != nil {
			return err
		}
		row, err := dbgen.New(tx).LockUssdException(ctx, uid)
		if err != nil {
			return readFailure(err, noException())
		}
		if row.AppID != where.app || row.EnvironmentID != where.env.ID {
			return noException()
		}
		if state := ExceptionState(row.State); state != StateActive && state != StateRequested {
			return plxerr.New(plxerr.PreconditionFailed, "the exception has ended already")
		}
		if err := approval.Withdraw(ctx, tx, storage.ID(row.ApprovalRequestID)); err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		out, err = s.end(ctx, tx, row, app.Environment, StateRevoked, p.Actor(), reason)
		return err
	})
	if err != nil {
		return Exception{}, err
	}
	return out, nil
}

// end closes an exception and audits it.
func (s *Service) end(ctx context.Context, tx pgx.Tx, row dbgen.UssdException, environment string, state ExceptionState, by audit.Actor, reason string) (Exception, error) {
	row, err := dbgen.New(tx).EndUssdException(ctx, dbgen.EndUssdExceptionParams{
		ID: row.ID, State: string(state), EndedBy: by.Display, EndedReason: reason, EndedAt: storage.Timestamp(s.now()),
	})
	if err != nil {
		return Exception{}, fmt.Errorf("registry: end the exception: %w", err)
	}
	action := audit.USSDExceptionRevoked
	if state == StateExpired {
		action = audit.USSDExceptionExpired
	}
	e := exceptionOf(row, environment)
	return e, s.audit(ctx, tx, storage.ID(row.OrganizationID), by, action, targetException, e.ID, environment+": "+reason)
}

// exceptionOf converts a row.
func exceptionOf(r dbgen.UssdException, environment string) Exception {
	return Exception{
		ExceptionRequest: ExceptionRequest{
			App: AppTarget{App: storage.ID(r.AppID), Environment: environment}, Channel: Channel(r.Channel), Guards: r.Guards,
			Factors: factorsOf(r.Factors), AcceptUnknownSIMSwap: r.AcceptUnknownSimSwap, Reason: r.Reason, ExpiresAt: storage.Time(r.ExpiresAt),
		},
		ID: storage.ID(r.ID), State: ExceptionState(r.State), ApprovalRequest: storage.ID(r.ApprovalRequestID),
		RequestedBy: r.RequestedBy, RequestedAt: storage.Time(r.RequestedAt), ApprovedBy: r.ApprovedBy, ApprovedAt: storage.Time(r.ApprovedAt),
		EndedBy: r.EndedBy, EndedReason: r.EndedReason, EndedAt: storage.Time(r.EndedAt), Version: r.Version,
	}
}

// factorsOf converts stored factors.
func factorsOf(in []string) []Factor {
	out := make([]Factor, len(in))
	for i, f := range in {
		out[i] = Factor(f)
	}
	return out
}

// exceptionDetail is what the audit log keeps of a request.
func exceptionDetail(e Exception) string {
	out := fmt.Sprintf("%s on %s with %s until %s", e.App.Environment, e.Channel, strings.Join(texts(e.Factors), ", "), e.ExpiresAt.UTC().Format(time.RFC3339))
	if len(e.Guards) > 0 {
		out += "; guards " + strings.Join(e.Guards, ", ")
	}
	if e.AcceptUnknownSIMSwap {
		out += "; an unknown SIM swap is accepted"
	}
	return out + ": " + e.Reason
}
