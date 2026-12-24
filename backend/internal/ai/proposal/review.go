// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"maps"
	"slices"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Preview is what a draft would be with some changes of a proposal.
type Preview struct {
	// Before and After hold the documents the changes touch.
	Before, After []Document
	// Conflicts are the changes that no longer fit the draft.
	Conflicts []ops.Conflict
}

// Decision is what a person accepts of a proposal, and how it is written.
type Decision struct {
	// Changes names the accepted changes; empty accepts every change that is
	// not security-relevant.
	Changes []int32
	// Session holds the editing locks of the drafts, and AppSession that of
	// the app's own draft; empty means Session. EditorSession and Step tag
	// the write, so that it can be undone.
	Session, AppSession, EditorSession, Step string
}

// Written is what accepting a proposal did.
type Written struct {
	Proposal Proposal
	Drafts   []document.DraftWritten
	// Conflicts were left out.
	Conflicts []ops.Conflict
}

// reviewed is a proposal with the draft it is held against.
type reviewed struct {
	Proposal
	draft   *draft
	current *ops.Project
	plugin  document.Plugin
}

// review reads a proposal that waits for a decision, and the draft as it is
// now.
func (s *Service) review(ctx context.Context, p auth.Principal, id string) (*reviewed, error) {
	var out reviewed
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		row, err := s.mine(ctx, q, p, id)
		if err != nil {
			return err
		}
		if err := s.open(row); err != nil {
			return err
		}
		out.Proposal, err = s.proposal(row)
		return err
	})
	if err != nil {
		return nil, err
	}
	if err := allowed(p, out.AppID, out.PluginID); err != nil {
		return nil, err
	}
	if out.PluginID != "" {
		if out.plugin, err = s.o.Drafts.GetPlugin(ctx, p, out.PluginID); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
	}
	lim, err := s.limits(ctx, p, out.AppID)
	if err != nil {
		return nil, err
	}
	if out.draft, err = s.draft(ctx, p, out.AppID); err != nil {
		return nil, err
	}
	if out.current, err = s.o.Runner.Project(out.draft.files, lim); err != nil {
		return nil, fmt.Errorf("proposal: %w", err)
	}
	return &out, nil
}

// Preview returns what the draft would be with the named changes, or with
// all of them. It writes nothing.
func (s *Service) Preview(ctx context.Context, p auth.Principal, id string, named []int32) (Preview, error) {
	r, err := s.review(ctx, p, id)
	if err != nil {
		return Preview{}, err
	}
	groups, err := groupsOf(r.Changes, named)
	if err != nil {
		return Preview{}, err
	}
	if len(named) == 0 {
		for _, c := range r.Changes {
			groups[c.Group] = true
		}
	}
	result, conflicts := ops.Accept(r.current, r.Changes, func(c ops.Change) bool { return groups[c.Group] })
	written, removed, err := result.Changed(r.current)
	if err != nil {
		return Preview{}, fmt.Errorf("proposal: %w", err)
	}
	out := Preview{Conflicts: conflicts}
	paths := append(slices.Collect(maps.Keys(written)), removed...)
	slices.Sort(paths)
	for _, path := range paths {
		out.Before = append(out.Before, Document{Path: path, Content: r.draft.files[path]})
		out.After = append(out.After, Document{Path: path, Content: written[path]})
	}
	return out, nil
}

// groupsOf returns the groups of the named changes: changes that need each
// other are accepted together.
func groupsOf(changes []ops.Change, named []int32) (map[int]bool, error) {
	groups := map[int]bool{}
	for _, id := range named {
		at := slices.IndexFunc(changes, func(c ops.Change) bool { return c.ID == int(id) })
		if at < 0 {
			return nil, plxerr.New(plxerr.InvalidFormat, "the proposal has no change %d", id)
		}
		groups[changes[at].Group] = true
	}
	return groups, nil
}

// choose returns the groups a decision accepts. A security-relevant change
// is accepted only by name (AI-042): not by "accept all", and not because
// another change of its group was named.
func choose(changes []ops.Change, named []int32) (map[int]bool, error) {
	groups, err := groupsOf(changes, named)
	if err != nil {
		return nil, err
	}
	if len(named) == 0 {
		for _, c := range changes {
			groups[c.Group] = true
		}
		for _, c := range changes {
			if len(c.Security) > 0 {
				delete(groups, c.Group)
			}
		}
		if len(changes) > 0 && len(groups) == 0 {
			return nil, plxerr.New(plxerr.PreconditionFailed, "every change of the proposal is security-relevant; accept them one by one")
		}
		return groups, nil
	}
	for _, c := range changes {
		if groups[c.Group] && len(c.Security) > 0 && !slices.Contains(named, int32(c.ID)) { //nolint:gosec // bounded by ai.operationsPerProposal
			return nil, plxerr.New(plxerr.PreconditionFailed, "change %d belongs to what you accept and is security-relevant (%s); accept it by name too", c.ID, c.Security[0])
		}
	}
	return groups, nil
}

// mostTries is how often Apply starts again when somebody saves a document
// at the same moment.
const mostTries = 3

// Apply writes the accepted changes to the drafts, as one change set and in
// one transaction with the decision. It takes the path of every other edit:
// the person needs the permission and the lock, every document is validated,
// and the step can be undone. A change that no longer fits is left out with
// its group; nobody's later edit is overwritten (AI-005).
func (s *Service) Apply(ctx context.Context, p auth.Principal, id string, d Decision) (Written, error) {
	for try := 1; ; try++ {
		out, err := s.apply(ctx, p, id, d)
		if code, _ := plxerr.CodeOf(err); code != plxerr.RevisionConflict || try == mostTries {
			return out, err
		}
	}
}

// apply is one try of Apply.
func (s *Service) apply(ctx context.Context, p auth.Principal, id string, d Decision) (Written, error) {
	r, err := s.review(ctx, p, id)
	if err != nil {
		return Written{}, err
	}
	groups, err := choose(r.Changes, d.Changes)
	if err != nil {
		return Written{}, err
	}
	result, conflicts := ops.Accept(r.current, r.Changes, func(c ops.Change) bool { return groups[c.Group] })
	accepted := acceptedOf(r.Changes, groups, conflicts)
	if len(accepted) == 0 && len(conflicts) > 0 {
		return Written{}, conflict(conflicts)
	}
	if err := unexpected(r.Changes, accepted, ops.Diff(r.current, result)); err != nil {
		return Written{}, err
	}
	drafts, err := r.edits(result, d)
	if err != nil {
		return Written{}, err
	}
	out := Written{Conflicts: conflicts}
	decide := func(ctx context.Context, tx pgx.Tx) error {
		detail := fmt.Sprintf("accepted=%d of=%d conflicts=%d", len(accepted), len(r.Changes), len(conflicts))
		out.Proposal, err = s.decide(ctx, tx, p, id, Applied, accepted, detail)
		return err
	}
	if len(drafts) == 0 {
		// The draft is that way already: only the decision is left to store.
		err = s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) error { return decide(ctx, tx) })
		return out, err
	}
	tag := document.Tag{EditorSession: d.EditorSession, Step: d.Step, Proposal: id}
	if out.Drafts, err = s.o.Drafts.ApplyChangeSetThen(ctx, p, r.AppID, tag, drafts, decide); err != nil {
		return Written{}, err //nolint:wrapcheck // a domain error
	}
	return out, nil
}

// acceptedOf lists the chosen changes that fit.
func acceptedOf(changes []ops.Change, groups map[int]bool, conflicts []ops.Conflict) []int32 {
	lost := map[int]bool{}
	for _, c := range conflicts {
		if at := slices.IndexFunc(changes, func(o ops.Change) bool { return o.ID == c.Change }); at >= 0 {
			lost[changes[at].Group] = true
		}
	}
	out := []int32{}
	for _, c := range changes {
		if groups[c.Group] && !lost[c.Group] {
			out = append(out, int32(c.ID)) //nolint:gosec // bounded by ai.operationsPerProposal
		}
	}
	return out
}

// conflict says that nothing of a proposal fits.
func conflict(conflicts []ops.Conflict) error {
	return plxerr.New(plxerr.AIChangeConflict, "nothing you accept fits the draft any more: %s. Ask again to have the model start from the draft as it is now", conflicts[0].Reason)
}

// unexpected refuses a result that holds what nobody accepted. The draft may
// have changed since the proposal was made, and with it what counts as
// security-relevant: a host the app used then can be new now.
func unexpected(changes []ops.Change, accepted []int32, now []ops.Change) error {
	if c, found := ops.Forbidden(now); found {
		return plxerr.New(plxerr.AIOperationNotAllowed, "the result changes %s of %s, which only a person may do", c.Path, c.File)
	}
	type mark struct{ file, reason string }
	known := map[mark]bool{}
	for _, c := range changes {
		if !slices.Contains(accepted, int32(c.ID)) { //nolint:gosec // bounded by ai.operationsPerProposal
			continue
		}
		for _, reason := range c.Security {
			known[mark{c.File, reason}] = true
		}
	}
	for _, c := range now {
		for _, reason := range c.Security {
			if !known[mark{c.File, reason}] {
				return plxerr.New(plxerr.AIChangeConflict, "the app has changed since the proposal was made, and now it %s in %s; ask again", reason, c.File)
			}
		}
	}
	return nil
}

// edits returns the change set that turns the draft into result, each draft
// under the session that holds its lock.
func (r *reviewed) edits(result *ops.Project, d Decision) ([]document.ChangeSetDraft, error) {
	written, removed, err := result.Changed(r.current)
	if err != nil {
		return nil, fmt.Errorf("proposal: %w", err)
	}
	byPlugin := map[string][]document.ChangeSetEdit{}
	add := func(e document.ChangeSetEdit) error {
		plugin, err := r.draft.pluginOf(e.Path, r.plugin)
		if err != nil {
			return err
		}
		e.IfRevision = r.draft.docs[e.Path].Revision // zero creates it
		byPlugin[plugin] = append(byPlugin[plugin], e)
		return nil
	}
	for _, path := range slices.Sorted(maps.Keys(written)) {
		if err := add(document.ChangeSetEdit{Path: path, Content: written[path]}); err != nil {
			return nil, err
		}
	}
	for _, path := range removed {
		if err := add(document.ChangeSetEdit{Path: path, Delete: true}); err != nil {
			return nil, err
		}
	}
	var out []document.ChangeSetDraft
	for _, plugin := range slices.Sorted(maps.Keys(byPlugin)) {
		session := d.Session
		if plugin == "" {
			session = cmp.Or(d.AppSession, d.Session)
		}
		out = append(out, document.ChangeSetDraft{PluginID: plugin, Session: session, Edits: byPlugin[plugin]})
	}
	return out, nil
}

// decide stores a person's decision, once.
func (s *Service) decide(ctx context.Context, tx pgx.Tx, p auth.Principal, id string, status Status, accepted []int32, detail string) (Proposal, error) {
	q := dbgen.New(tx)
	row, err := q.GetAIProposalForUpdate(ctx, storage.MustUUID(id))
	if errors.Is(err, pgx.ErrNoRows) {
		return Proposal{}, plxerr.New(plxerr.AIProposalClosed, "the proposal has expired; ask again")
	}
	if err != nil {
		return Proposal{}, fmt.Errorf("proposal: %w", err)
	}
	if err := s.open(row); err != nil {
		return Proposal{}, err
	}
	if row, err = q.DecideAIProposal(ctx, dbgen.DecideAIProposalParams{ID: row.ID, Status: string(status), Accepted: accepted}); err != nil {
		return Proposal{}, fmt.Errorf("proposal: %w", err)
	}
	action := audit.AIProposalApplied
	if status == Rejected {
		action = audit.AIProposalRejected
	}
	if err := s.record(ctx, tx, p.OrganizationID, p.Actor(), action, id, detail); err != nil {
		return Proposal{}, err
	}
	return s.proposal(row)
}

// Reject closes a proposal without writing anything.
func (s *Service) Reject(ctx context.Context, p auth.Principal, id string) (Proposal, error) {
	var out Proposal
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := s.mine(ctx, q, p, id)
		if err != nil {
			return err
		}
		out, err = s.decide(ctx, tx, p, storage.ID(row.ID), Rejected, []int32{}, "")
		return err
	})
	return out, err
}
