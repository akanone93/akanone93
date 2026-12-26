// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/usage"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Ask is what a person asks for.
type Ask struct {
	AppID string
	// PluginID is empty to work on the app's own documents.
	PluginID string
	Task     prompts.Task
	Prompt   string
	// Document is the path of the document the request is about; empty for a
	// new one. Nodes are what is selected in it.
	Document string
	Nodes    []string
}

// subjects are the kinds of documents a task can be about.
var subjects = map[prompts.Task][]schema.DocumentKind{
	prompts.Page:  {schema.KindPage, schema.KindComponent},
	prompts.Edit:  {schema.KindPage, schema.KindComponent},
	prompts.Graph: {schema.KindActionGraph},
	prompts.Mock:  {schema.KindPage, schema.KindComponent, schema.KindPlugin, schema.KindApp},
	// A plugin's pages are made from the whole plugin, not from a document.
	prompts.Plugin: nil,
}

// check refuses a request that no model could do anything with.
func (a Ask) check(lim limits.Set) error {
	kinds, known := subjects[a.Task]
	place, isDocument := schema.PlaceOf(a.Document)
	switch {
	case !known:
		return plxerr.New(plxerr.InvalidFormat, "there is no AI task %q", a.Task)
	case a.Document == "" && (a.Task == prompts.Edit || a.Task == prompts.Mock):
		return plxerr.New(plxerr.MissingProperty, "the task %s is about a document; name it", a.Task)
	case a.Document == "" && a.PluginID == "":
		return plxerr.New(plxerr.MissingProperty, "the task %s creates a document in a plugin; name the plugin", a.Task)
	case a.Document != "" && (!isDocument || !slices.Contains(kinds, place.Kind)):
		return plxerr.New(plxerr.InvalidFormat, "the task %s cannot work on %q", a.Task, a.Document)
	case len(a.Nodes) > 0 && a.Document == "":
		return plxerr.New(plxerr.MissingProperty, "a selection is in a document; name it")
	case int64(len(a.Nodes)) > lim.Get(limits.PageNodes):
		return plxerr.New(plxerr.LimitExceeded, "the selection has %d elements, above the limit page.nodes = %d", len(a.Nodes), lim.Get(limits.PageNodes))
	}
	for _, id := range a.Nodes {
		if _, err := parseID(id, "element"); err != nil {
			return err
		}
	}
	return checkPrompt(a.Prompt, lim)
}

// checkPrompt refuses a prompt that must not reach a model, before it is
// stored (AI-040).
func checkPrompt(prompt string, lim limits.Set) error {
	most := lim.Get(limits.AiPromptBytes)
	switch {
	case strings.TrimSpace(prompt) == "":
		return plxerr.New(plxerr.MissingProperty, "say what the model should do")
	case int64(len(prompt)) > most:
		return plxerr.New(plxerr.LimitExceeded, "the prompt has %d bytes, above the limit ai.promptBytes = %d", len(prompt), most)
	case compiler.HoldsSecret(prompt):
		return plxerr.New(plxerr.AISecretInText, "the prompt holds a text that looks like a credential; take it out and ask again. Nothing was stored or sent")
	}
	return nil
}

// Start queues a request.
func (s *Service) Start(ctx context.Context, p auth.Principal, ask Ask) (Proposal, error) {
	if err := allowed(p, ask.AppID, ask.PluginID); err != nil {
		return Proposal{}, err
	}
	if ask.PluginID != "" {
		plugin, err := s.o.Drafts.GetPlugin(ctx, p, ask.PluginID)
		if err != nil {
			return Proposal{}, err //nolint:wrapcheck // a domain error
		}
		if plugin.AppID != ask.AppID {
			return Proposal{}, plxerr.New(plxerr.ResourceNotFound, "no such plugin in this app")
		}
	}
	lim, err := s.limits(ctx, p, ask.AppID)
	if err != nil {
		return Proposal{}, err
	}
	if err := ask.check(lim); err != nil {
		return Proposal{}, err
	}
	if ask.Document != "" {
		if _, err := s.o.Drafts.GetDocument(ctx, p, ask.AppID, ask.PluginID, ask.Document); err != nil {
			return Proposal{}, err //nolint:wrapcheck // a domain error
		}
	}
	return s.admit(ctx, p, ask, "", lim)
}

// Refine asks for a change of a proposal. The new request starts from the
// draft with the proposal's changes, and replaces it once it is ready.
func (s *Service) Refine(ctx context.Context, p auth.Principal, id, prompt string) (Proposal, error) {
	earlier, err := s.Get(ctx, p, id)
	if err != nil {
		return Proposal{}, err
	}
	if err := allowed(p, earlier.AppID, earlier.PluginID); err != nil {
		return Proposal{}, err
	}
	lim, err := s.limits(ctx, p, earlier.AppID)
	if err != nil {
		return Proposal{}, err
	}
	if err := checkPrompt(prompt, lim); err != nil {
		return Proposal{}, err
	}
	return s.admit(ctx, p, Ask{
		AppID: earlier.AppID, PluginID: earlier.PluginID, Task: earlier.Task, Prompt: prompt, Document: earlier.Document, Nodes: earlier.Nodes,
	}, earlier.ID, lim)
}

// limits returns the limits in force for an app.
func (s *Service) limits(ctx context.Context, p auth.Principal, appID string) (limits.Set, error) {
	var lim limits.Set
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) (err error) {
		lim, err = s.o.Limits(ctx, tx, p.OrganizationID, appID)
		return err
	})
	return lim, err
}

// admit checks a request against the policy, the quotas and the queue, and
// stores it with its job and its audit entry in one transaction.
func (s *Service) admit(ctx context.Context, p auth.Principal, ask Ask, follows string, lim limits.Set) (Proposal, error) {
	id, err := s.o.IDs.New()
	if err != nil {
		return Proposal{}, fmt.Errorf("proposal: %w", err)
	}
	app, err := parseID(ask.AppID, "app")
	if err != nil {
		return Proposal{}, err
	}
	plugin, err := storage.NullUUID(ask.PluginID)
	if err != nil {
		return Proposal{}, plxerr.New(plxerr.InvalidFormat, "the plugin identifier is not valid")
	}
	var out Proposal
	org := p.OrganizationID
	err = s.inTx(ctx, org, p.UserID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if follows != "" {
			earlier, err := q.GetAIProposalForUpdate(ctx, storage.MustUUID(follows))
			if err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			if err := s.open(earlier); err != nil {
				return err
			}
		}
		if err := s.room(ctx, tx, q, p, ask.Task, lim); err != nil {
			return err
		}
		row, err := q.CreateAIProposal(ctx, dbgen.CreateAIProposalParams{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(org), AppID: app, PluginID: plugin, UserID: storage.MustUUID(p.UserID),
			Task: string(ask.Task), Prompt: ask.Prompt, Document: ask.Document, Nodes: append([]string{}, ask.Nodes...),
			Follows: optional(follows), ExpiresAt: storage.Timestamp(s.o.Now().Add(s.o.Retention)),
		})
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if err := s.o.Queue(ctx, tx, org, id); err != nil {
			return fmt.Errorf("proposal: queue the request: %w", err)
		}
		if out, err = s.proposal(row); err != nil {
			return err
		}
		return s.record(ctx, tx, org, p.Actor(), audit.AIRequested, id, "task="+string(ask.Task))
	})
	return out, err
}

// optional converts an identifier of ours that may be missing.
func optional(id string) pgtype.UUID {
	if id == "" {
		return pgtype.UUID{}
	}
	return storage.MustUUID(id)
}

// open refuses a proposal that no longer waits for a decision.
func (s *Service) open(row dbgen.AiProposal) error {
	switch {
	case Status(row.Status).Active():
		return plxerr.New(plxerr.PreconditionFailed, "the model is still working on this proposal")
	case Status(row.Status) != Ready:
		return plxerr.New(plxerr.AIProposalClosed, "the proposal is %s; there is nothing to decide", row.Status)
	case !s.o.Now().Before(storage.Time(row.ExpiresAt)):
		return plxerr.New(plxerr.AIProposalClosed, "the proposal has expired; ask again")
	}
	return nil
}

// room checks that a model does the task and that the quotas and the queue
// have room for one more request. It holds the organisation's lock, so that
// two requests cannot both take the last place.
func (s *Service) room(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, p auth.Principal, task prompts.Task, lim limits.Set) error {
	org := p.OrganizationID
	if err := q.LockAIRequests(ctx, org); err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	if _, err := s.o.Models.Targets(ctx, tx, org, task); err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	if err := usage.Allow(ctx, tx, org, p.UserID, lim, s.o.Now()); err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	n, err := q.CountAIRequests(ctx, dbgen.CountAIRequestsParams{OrganizationID: storage.MustUUID(org), UserID: storage.MustUUID(p.UserID)})
	if err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	if most := lim.Get(limits.AiQueuedPerOrganization); n.Queued >= most {
		return plxerr.New(plxerr.AIQuotaExceeded, "%d requests of the organisation are waiting already, the limit ai.queuedPerOrganization; try again in a few minutes", most)
	}
	return nil
}

// Cancel stops a request that has not finished. Cancelling one that was
// cancelled already changes nothing.
func (s *Service) Cancel(ctx context.Context, p auth.Principal, id string) (Proposal, error) {
	var out Proposal
	var ended bool
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := s.mine(ctx, q, p, id)
		if err != nil {
			return err
		}
		cancelled, err := q.CancelAIProposal(ctx, row.ID)
		switch {
		case errors.Is(err, pgx.ErrNoRows):
			if row, err = q.GetAIProposal(ctx, row.ID); err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			if Status(row.Status) != Cancelled {
				return plxerr.New(plxerr.AIProposalClosed, "the request has ended already; the proposal is %s", row.Status)
			}
			out, err = s.proposal(row)
			return err
		case err != nil:
			return fmt.Errorf("proposal: %w", err)
		}
		ended = true
		if err := q.DeleteAIAnswers(ctx, row.ID); err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if out, err = s.proposal(cancelled); err != nil {
			return err
		}
		return s.record(ctx, tx, p.OrganizationID, p.Actor(), audit.AIAnswered, id, answered(out))
	})
	if err != nil {
		return Proposal{}, err
	}
	if ended {
		s.ended(ctx, p.OrganizationID, out)
	}
	return out, nil
}

// answered is the detail of an audit entry about a request that ended. It
// holds nothing the person or the model wrote.
func answered(p Proposal) string {
	detail := fmt.Sprintf("task=%s outcome=%s", p.Task, p.Status)
	if p.ErrorCode != "" {
		detail += " code=" + p.ErrorCode
	}
	if p.Model == "" {
		return detail
	}
	return detail + fmt.Sprintf(" provider=%q model=%q calls=%d inputTokens=%d outputTokens=%d", p.Provider, p.Model, p.Calls, p.Usage.InputTokens, p.Usage.OutputTokens)
}

// record appends an audit entry about a proposal.
func (s *Service) record(ctx context.Context, tx pgx.Tx, organizationID string, actor audit.Actor, action audit.Action, id, detail string) error {
	_, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: organizationID, Actor: actor, Action: action, TargetKind: "ai_proposal", TargetID: id, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	return nil
}
