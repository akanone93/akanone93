// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package setup

import (
	"context"
	"errors"
	"fmt"
	"slices"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// AnyTask stands for every task without a choice of its own.
const AnyTask prompts.Task = ""

// defaultTask is how AnyTask is stored.
const defaultTask = "default"

// Choice says which model does a task, and which one takes over when its
// provider is not available.
type Choice struct {
	Task                     prompts.Task
	ModelID, FallbackModelID string
	// Installation is true for the installation's choice.
	Installation bool
}

// Policy is what an organisation allows (AI-040).
type Policy string

// The policies.
const (
	PolicyOff   Policy = "off"
	PolicyLocal Policy = "local"
	PolicyAny   Policy = "any"
)

// listChoices reads the choices a scope sees.
func listChoices(ctx context.Context, q *dbgen.Queries, sc Scope) ([]Choice, error) {
	rows, err := q.ListAITaskModels(ctx, sc.org())
	if err != nil {
		return nil, failure(err, "AI task")
	}
	out := make([]Choice, 0, len(rows))
	for _, row := range rows {
		task := prompts.Task(row.Task)
		if row.Task == defaultTask {
			task = AnyTask
		}
		out = append(out, Choice{
			Task: task, ModelID: storage.ID(row.ModelID), FallbackModelID: storage.ID(row.FallbackModelID),
			Installation: !row.OrganizationID.Valid,
		})
	}
	return out, nil
}

// stored returns a task as stored.
func stored(task prompts.Task) (string, error) {
	if task == AnyTask {
		return defaultTask, nil
	}
	if !slices.Contains(prompts.Tasks(), task) {
		return "", plxerr.New(plxerr.InvalidEnumValue, "there is no AI task %q", task)
	}
	return string(task), nil
}

// becomeDefault makes a scope's first model do every task.
func (s *Service) becomeDefault(ctx context.Context, q *dbgen.Queries, sc Scope, model dbgen.AiModel) error {
	choices, err := listChoices(ctx, q, sc)
	if err != nil {
		return err
	}
	own := func(c Choice) bool { return c.Installation == (sc.organizationID == "") }
	if slices.ContainsFunc(choices, own) {
		return nil
	}
	return s.choose(ctx, q, sc, defaultTask, model.ID, pgtype.UUID{})
}

// choose stores a choice.
func (s *Service) choose(ctx context.Context, q *dbgen.Queries, sc Scope, task string, model, fallback pgtype.UUID) error {
	id, err := s.o.IDs.New()
	if err != nil {
		return fmt.Errorf("setup: %w", err)
	}
	if _, err := q.SetAITaskModel(ctx, dbgen.SetAITaskModelParams{
		ID: storage.MustUUID(id), OrganizationID: sc.org(), Task: task, ModelID: model, FallbackModelID: fallback,
	}); err != nil {
		return failure(err, "AI task")
	}
	return nil
}

// SetChoice says which model does a task in a scope. An empty model removes
// the scope's choice. An organisation may choose any model it sees, the
// installation only its own.
func (s *Service) SetChoice(ctx context.Context, sc Scope, task prompts.Task, modelID, fallbackID string) ([]Choice, error) {
	name, err := stored(task)
	if err != nil {
		return nil, err
	}
	if modelID == "" && fallbackID != "" || modelID != "" && modelID == fallbackID {
		return nil, plxerr.New(plxerr.InvalidFormat, "a task has a model, and another one that takes over when it is not available")
	}
	var out []Choice
	err = s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if err := s.replaceChoice(ctx, q, sc, name, modelID, fallbackID); err != nil {
			return err
		}
		if out, err = listChoices(ctx, q, sc); err != nil {
			return err
		}
		return s.record(ctx, tx, sc, audit.AITaskModelSet, "ai_task", name, fmt.Sprintf("model=%s fallback=%s", modelID, fallbackID))
	})
	return out, err
}

// replaceChoice stores a scope's choice for a task, or removes it.
func (s *Service) replaceChoice(ctx context.Context, q *dbgen.Queries, sc Scope, task, modelID, fallbackID string) error {
	if modelID == "" {
		if _, err := q.DeleteAITaskModel(ctx, dbgen.DeleteAITaskModelParams{Task: task, OrganizationID: sc.org()}); err != nil {
			return failure(err, "AI task")
		}
		return nil
	}
	model, err := seen(ctx, q, sc, modelID)
	if err != nil {
		return err
	}
	var fallback pgtype.UUID
	if fallbackID != "" {
		if fallback, err = seen(ctx, q, sc, fallbackID); err != nil {
			return err
		}
	}
	return s.choose(ctx, q, sc, task, model, fallback)
}

// seen checks that a scope may choose a model.
func seen(ctx context.Context, q *dbgen.Queries, sc Scope, id string) (pgtype.UUID, error) {
	uid, err := parseID(id, "model")
	if err != nil {
		return pgtype.UUID{}, err
	}
	row, err := q.GetAIModel(ctx, uid)
	if err != nil {
		return pgtype.UUID{}, failure(err, "AI model")
	}
	if sc.organizationID == "" && row.OrganizationID.Valid {
		return pgtype.UUID{}, plxerr.New(plxerr.ResourceNotFound, "no such AI model")
	}
	return uid, nil
}

// GetPolicy returns what an organisation allows, and whether the
// installation permits AI at all. Everybody in the organisation may know.
func (s *Service) GetPolicy(ctx context.Context, organizationID string) (policy Policy, enabled bool, err error) {
	err = s.inTx(ctx, organizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		policy, err = readPolicy(ctx, q, organizationID)
		return err
	})
	return policy, s.o.Enabled, err
}

// readPolicy reads an organisation's policy; without one its AI is off.
func readPolicy(ctx context.Context, q *dbgen.Queries, organizationID string) (Policy, error) {
	row, err := q.GetAIPolicy(ctx, storage.MustUUID(organizationID))
	if errors.Is(err, pgx.ErrNoRows) {
		return PolicyOff, nil
	}
	if err != nil {
		return PolicyOff, failure(err, "AI policy")
	}
	return Policy(row.Providers), nil
}

// SetPolicy changes what the organisation allows.
func (s *Service) SetPolicy(ctx context.Context, sc Scope, policy Policy) error {
	if sc.organizationID == "" {
		return plxerr.New(plxerr.InvalidFormat, "a policy is an organisation's")
	}
	if !slices.Contains([]Policy{PolicyOff, PolicyLocal, PolicyAny}, policy) {
		return plxerr.New(plxerr.InvalidEnumValue, "an organisation allows no AI (off), only local providers (local), or any (any)")
	}
	return s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if _, err := q.SetAIPolicy(ctx, dbgen.SetAIPolicyParams{OrganizationID: sc.org(), Providers: string(policy)}); err != nil {
			return failure(err, "AI policy")
		}
		return s.record(ctx, tx, sc, audit.AIPolicySet, "organization", sc.organizationID, "providers="+string(policy))
	})
}

// Target is a model that a request can go to.
type Target struct {
	ProviderID, Provider, BaseURL string
	ModelID                       string
	// Model is the provider's name of the model, Name the one people see.
	Model, Name   string
	Local         bool
	Profile       provider.Profile
	ContextTokens int
}

// target joins a model with its provider.
func (s *Service) target(p dbgen.AiProvider, row dbgen.AiModel) (Target, error) {
	m, err := modelOf(row)
	if err != nil {
		return Target{}, err
	}
	return Target{
		ProviderID: storage.ID(p.ID), Provider: p.Name, BaseURL: p.BaseUrl, ModelID: m.ID, Model: m.Model, Name: m.Name,
		Local: s.local(p), Profile: m.Profile, ContextTokens: m.ContextTokens,
	}, nil
}

// Targets returns the models that do a task for an organisation: the chosen
// one and, if there is one, the one that takes over. The error says why
// there is none: PLX-9006 when AI is not allowed, PLX-9005 when nobody chose
// a model or the chosen one cannot be used.
//
// The organisation's choice for the task wins, then its choice for every
// task, then the installation's two. A choice that cannot be used is not
// skipped in favour of a weaker one: the request would go to a provider that
// nobody chose for it.
func (s *Service) Targets(ctx context.Context, tx pgx.Tx, organizationID string, task prompts.Task) ([]Target, error) {
	if !s.o.Enabled {
		return nil, errOff()
	}
	q := dbgen.New(tx)
	policy, err := readPolicy(ctx, q, organizationID)
	if err != nil {
		return nil, err
	}
	if policy == PolicyOff {
		return nil, plxerr.New(plxerr.AINotAllowed, "AI is off in this organisation; an administrator turns it on under AI")
	}
	choices, err := listChoices(ctx, q, Scope{organizationID: organizationID})
	if err != nil {
		return nil, err
	}
	for _, installation := range []bool{false, true} {
		for _, name := range []prompts.Task{task, AnyTask} {
			i := slices.IndexFunc(choices, func(c Choice) bool { return c.Task == name && c.Installation == installation })
			if i < 0 {
				continue
			}
			targets, err := s.usable(ctx, q, choices[i], policy)
			if err != nil || len(targets) > 0 {
				return targets, err
			}
		}
	}
	return nil, plxerr.New(plxerr.AIModelNotConfigured, "no AI model is set up for this; an administrator adds one under AI")
}

// usable returns those models of a choice that can be used. It returns none
// and no error when the organisation is not offered the installation's
// choice.
func (s *Service) usable(ctx context.Context, q *dbgen.Queries, c Choice, policy Policy) ([]Target, error) {
	var out []Target
	var why error
	for _, id := range []string{c.ModelID, c.FallbackModelID} {
		if id == "" {
			continue
		}
		t, err := s.oneTarget(ctx, q, id, policy)
		var known *plxerr.Error
		switch {
		case err == nil:
			out = append(out, t)
		case !errors.As(err, &known):
			return nil, err
		case known.Code != plxerr.ResourceNotFound && why == nil:
			why = err
		}
	}
	if len(out) > 0 {
		return out, nil
	}
	return nil, why
}

// oneTarget reads a model with its provider and says why it cannot be used.
func (s *Service) oneTarget(ctx context.Context, q *dbgen.Queries, modelID string, policy Policy) (Target, error) {
	row, err := q.GetAIModel(ctx, storage.MustUUID(modelID))
	if err != nil {
		return Target{}, failure(err, "AI model")
	}
	p, err := q.GetAIProvider(ctx, row.ProviderID)
	if err != nil {
		return Target{}, failure(err, "AI provider")
	}
	t, err := s.target(p, row)
	switch {
	case err != nil:
		return Target{}, err
	case policy == PolicyLocal && !t.Local:
		return Target{}, plxerr.New(plxerr.AINotAllowed, "this organisation allows only models inside the installation, and %s is not one", t.Name)
	case !p.Enabled:
		return Target{}, plxerr.New(plxerr.AIModelNotConfigured, "the provider %s is switched off", p.Name)
	case t.Profile.Format == "":
		return Target{}, plxerr.New(plxerr.AIModelNotConfigured, "%s has not passed its test yet; an administrator sees the reason under AI", t.Name)
	}
	return t, nil
}
