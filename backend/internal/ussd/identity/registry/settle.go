// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"errors"
	"fmt"
	"strings"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// settleBatch is how many exceptions a pass reads at once.
const settleBatch = 100

// settler is who the audit log names for what happens by itself.
func settler() audit.Actor {
	return audit.Actor{Kind: "system", ID: "ussd-exceptions", Display: "Plux"}
}

// Settle puts the exceptions of an organisation in force whose approval has
// been given, and ends those that were refused or whose time is up. It
// returns how many it changed. It runs as a job of the worker role, so that
// an exception starts with its approval and nobody has to ask again; a reader
// leaves out what has expired without it.
func (s *Service) Settle(ctx context.Context, organizationID string) (int, error) {
	org, err := storage.UUID(organizationID)
	if err != nil {
		return 0, invalidID("organisation")
	}
	tenant, changed, after := storage.Tenant{OrganizationID: organizationID}, 0, storage.Cursor{}.AfterID()
	var failed error
	for {
		var rows []dbgen.UssdException
		err := s.o.DB.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			rows, err = dbgen.New(tx).ListOpenUssdExceptions(ctx, dbgen.ListOpenUssdExceptionsParams{OrganizationID: org, AfterID: after, PageSize: settleBatch})
			return err //nolint:wrapcheck // wrapped below
		})
		if err != nil {
			return changed, fmt.Errorf("registry: list the open exceptions: %w", err)
		}
		for _, row := range rows {
			// One transaction each: a change freeze that holds one back is no
			// reason to leave another one in force after its end.
			var did bool
			err := s.o.DB.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
				did, err = s.settle(ctx, tx, row.ID)
				return err
			})
			if err != nil {
				failed = errors.Join(failed, fmt.Errorf("registry: settle exception %s: %w", storage.ID(row.ID), err))
			} else if did {
				changed++
			}
			after = row.ID
		}
		if len(rows) < settleBatch {
			return changed, failed
		}
	}
}

// settle brings one exception up to date.
func (s *Service) settle(ctx context.Context, tx pgx.Tx, id pgtype.UUID) (bool, error) {
	q := dbgen.New(tx)
	// Read without a lock, because the approval engine may write in a
	// transaction of its own (approval.Require). What is written below asks
	// for the state again.
	row, err := q.GetUssdException(ctx, id)
	if err != nil {
		return false, readFailure(err, noException())
	}
	env, err := q.GetEnvironment(ctx, row.EnvironmentID)
	if err != nil {
		return false, readFailure(err, noException())
	}
	if !s.now().Before(storage.Time(row.ExpiresAt)) {
		if err := approval.Withdraw(ctx, tx, storage.ID(row.ApprovalRequestID)); err != nil {
			return false, err //nolint:wrapcheck // a domain error
		}
		_, err := s.end(ctx, tx, row, env.Key, StateExpired, settler(), "its end date has passed")
		return err == nil, err
	}
	if ExceptionState(row.State) != StateRequested {
		return false, nil
	}
	request, err := q.GetApprovalRequest(ctx, row.ApprovalRequestID)
	if err != nil {
		return false, readFailure(err, noException())
	}
	switch over := !s.now().Before(storage.Time(request.ExpiresAt)); {
	case request.Status == approval.StatusRejected:
		_, err := s.end(ctx, tx, row, env.Key, StateRevoked, settler(), "the approval was refused")
		return err == nil, err
	case over || request.Status == approval.StatusSuperseded:
		_, err := s.end(ctx, tx, row, env.Key, StateExpired, settler(), "nobody approved it in time")
		return err == nil, err
	case request.Status != approval.StatusApproved:
		return false, nil
	}
	return s.activate(ctx, tx, row, env, request)
}

// activate puts an approved exception in force. The engine has the last
// word: it checks the decisions against the policies of now and the content
// of now, and spends the approval in the same transaction.
func (s *Service) activate(ctx context.Context, tx pgx.Tx, row dbgen.UssdException, env dbgen.Environment, request dbgen.ApprovalRequest) (bool, error) {
	a, err := artifact(row, env)
	if err != nil {
		return false, err
	}
	a.Requester = audit.Actor{Kind: request.RequestedByKind, ID: request.RequestedByID, Display: request.RequestedBy}
	if err := approval.Require(ctx, s.o.Approvals, tx, a); err != nil {
		return false, err //nolint:wrapcheck // a refusal that names the request
	}
	q := dbgen.New(tx)
	decisions, err := q.ListApprovalDecisions(ctx, request.ID)
	if err != nil {
		return false, fmt.Errorf("registry: read the decisions: %w", err)
	}
	var by []string
	for _, d := range decisions {
		if d.Decision == approval.DecisionApprove {
			by = append(by, d.Decider)
		}
	}
	approvers := strings.Join(by, ", ")
	if _, err := q.ActivateUssdException(ctx, dbgen.ActivateUssdExceptionParams{ID: row.ID, ApprovedBy: approvers, ApprovedAt: storage.Timestamp(s.now())}); err != nil {
		return false, fmt.Errorf("registry: activate the exception: %w", err)
	}
	return true, s.audit(ctx, tx, storage.ID(row.OrganizationID), settler(), audit.USSDExceptionApproved, targetException, storage.ID(row.ID),
		fmt.Sprintf("%s: approved by %s, request %s", env.Key, approvers, storage.ID(request.ID)))
}
