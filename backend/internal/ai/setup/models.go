// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package setup

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"
	"unicode"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// TestStatus is how far the test of a model is.
type TestStatus string

// The states of a test.
const (
	Untested TestStatus = "untested"
	Testing  TestStatus = "testing"
	Passed   TestStatus = "passed"
	Failed   TestStatus = "failed"
)

// Model is one model of a provider.
type Model struct {
	ID, ProviderID string
	// Model is the provider's name for it, Name the one people see.
	Model, Name string
	// ContextTokens is the size of its context window; zero while nobody has
	// said it: Plux does not guess (ADR-0017).
	ContextTokens int
	Test          TestStatus
	// TestCode and TestMessage say why the last test failed.
	TestCode, TestMessage string
	TestedAt              time.Time
	// Profile is what the last test that passed measured. A model can be used
	// once it has one, also while it is tested again.
	Profile provider.Profile
}

// Usable reports whether the model has shown what it can do.
func (m Model) Usable() bool { return m.Profile.Format != "" }

// modelOf converts a stored model.
func modelOf(row dbgen.AiModel) (Model, error) {
	m := Model{
		ID: storage.ID(row.ID), ProviderID: storage.ID(row.ProviderID), Model: row.Model, Name: row.Name,
		ContextTokens: int(row.ContextTokens), Test: TestStatus(row.TestStatus), TestCode: row.TestCode,
		TestMessage: row.TestMessage, TestedAt: storage.Time(row.TestedAt),
	}
	if err := json.Unmarshal(row.Profile, &m.Profile); err != nil {
		return Model{}, fmt.Errorf("setup: read a model's profile: %w", err)
	}
	return m, nil
}

// maxContextTokens bounds what an administrator may enter: ten times the
// largest window known, so that a typing error is caught.
const maxContextTokens = 20_000_000

// checkModel validates what an administrator says about a model.
func checkModel(model, name string, contextTokens int) (string, error) {
	if model == "" || len(model) > 200 || strings.ContainsFunc(model, func(r rune) bool { return !unicode.IsPrint(r) || unicode.IsSpace(r) }) {
		return "", plxerr.New(plxerr.InvalidFormat, "a model is named as its provider names it, in up to 200 characters without spaces")
	}
	if name = strings.TrimSpace(name); name == "" {
		name = model
	}
	if len([]rune(name)) > nameLength && name != model {
		return "", plxerr.New(plxerr.InvalidFormat, "a name has up to %d characters", nameLength)
	}
	if contextTokens < 0 || contextTokens > maxContextTokens {
		return "", plxerr.New(plxerr.InvalidFormat, "a context window has up to %d tokens; 0 means that it is not known", maxContextTokens)
	}
	return name, nil
}

// CreateModel adds a model of a provider and has it tested. The first model
// of a scope does every task until somebody chooses otherwise.
func (s *Service) CreateModel(ctx context.Context, sc Scope, providerID, model, name string, contextTokens int) (Model, error) {
	if err := s.permitted(); err != nil {
		return Model{}, err
	}
	model = strings.TrimSpace(model)
	name, err := checkModel(model, name, contextTokens)
	if err != nil {
		return Model{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Model{}, fmt.Errorf("setup: %w", err)
	}
	var out Model
	err = s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		p, err := owned(ctx, q, sc, providerID)
		if err != nil {
			return err
		}
		n, err := q.CountAIModels(ctx, p.ID)
		if err != nil {
			return failure(err, "AI model")
		}
		if err := s.fits(ctx, tx, sc, limits.AiModelsPerProvider, n+1); err != nil {
			return err
		}
		row, err := q.CreateAIModel(ctx, dbgen.CreateAIModelParams{
			ID: storage.MustUUID(id), ProviderID: p.ID, OrganizationID: p.OrganizationID, Model: model, Name: name,
			ContextTokens: int32(contextTokens), //nolint:gosec // bounded by checkModel
		})
		if err != nil {
			return failure(err, "AI model")
		}
		if err := s.record(ctx, tx, sc, audit.AIModelCreated, "ai_model", id, "provider="+p.Key+" model="+model); err != nil {
			return err
		}
		if err := s.becomeDefault(ctx, q, sc, row); err != nil {
			return err
		}
		out, err = s.test(ctx, tx, q, sc, row)
		return err
	})
	return out, err
}

// ownedModel reads a model of a provider the scope administers.
func ownedModel(ctx context.Context, q *dbgen.Queries, sc Scope, id string) (dbgen.AiModel, error) {
	uid, err := parseID(id, "model")
	if err != nil {
		return dbgen.AiModel{}, err
	}
	row, err := q.GetAIModel(ctx, uid)
	if err != nil {
		return dbgen.AiModel{}, failure(err, "AI model")
	}
	if storage.ID(row.OrganizationID) != sc.organizationID {
		return dbgen.AiModel{}, plxerr.New(plxerr.ResourceNotFound, "no such AI model")
	}
	return row, nil
}

// UpdateModel changes a model's name and context window.
func (s *Service) UpdateModel(ctx context.Context, sc Scope, id, name string, contextTokens int) (Model, error) {
	var out Model
	err := s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := ownedModel(ctx, q, sc, id)
		if err != nil {
			return err
		}
		name, err := checkModel(row.Model, name, contextTokens)
		if err != nil {
			return err
		}
		row, err = q.UpdateAIModel(ctx, dbgen.UpdateAIModelParams{
			ID: row.ID, Name: name, ContextTokens: int32(contextTokens), //nolint:gosec // bounded by checkModel
		})
		if err != nil {
			return failure(err, "AI model")
		}
		if out, err = modelOf(row); err != nil {
			return err
		}
		return s.record(ctx, tx, sc, audit.AIModelUpdated, "ai_model", id, fmt.Sprintf("model=%s contextTokens=%d", row.Model, contextTokens))
	})
	return out, err
}

// DeleteModel removes a model and the choices that name it.
func (s *Service) DeleteModel(ctx context.Context, sc Scope, id string) error {
	return s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := ownedModel(ctx, q, sc, id)
		if err != nil {
			return err
		}
		if _, err := q.DeleteAIModel(ctx, row.ID); err != nil {
			return failure(err, "AI model")
		}
		return s.record(ctx, tx, sc, audit.AIModelDeleted, "ai_model", id, "model="+row.Model)
	})
}

// TestModel has a model tested again.
func (s *Service) TestModel(ctx context.Context, sc Scope, id string) (Model, error) {
	if err := s.permitted(); err != nil {
		return Model{}, err
	}
	var out Model
	err := s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := ownedModel(ctx, q, sc, id)
		if err != nil {
			return err
		}
		out, err = s.test(ctx, tx, q, sc, row)
		return err
	})
	return out, err
}

// test marks a model as being tested and queues the test.
func (s *Service) test(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, sc Scope, row dbgen.AiModel) (Model, error) {
	row, err := q.StartAIModelTest(ctx, row.ID)
	if err != nil {
		return Model{}, failure(err, "AI model")
	}
	if err := s.o.QueueTest(ctx, tx, sc.organizationID, storage.ID(row.ID)); err != nil {
		return Model{}, fmt.Errorf("setup: queue a test: %w", err)
	}
	return modelOf(row)
}

// RunTest measures a model and stores the result (ADR-0017). It runs in the
// ai role: the questions are fixed and hold nothing of anybody's. answers is
// the JSON Schema a model is asked to follow.
func (s *Service) RunTest(ctx context.Context, organizationID, modelID string, answers json.RawMessage) error {
	id, err := parseID(modelID, "model")
	if err != nil {
		return err
	}
	var target Target
	var lim limits.Set
	err = s.inTx(ctx, organizationID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := q.GetAIModel(ctx, id)
		if err != nil {
			return failure(err, "AI model")
		}
		p, err := q.GetAIProvider(ctx, row.ProviderID)
		if err != nil {
			return failure(err, "AI provider")
		}
		if lim, err = s.o.Limits(ctx, tx, organizationID); err != nil {
			return fmt.Errorf("setup: %w", err)
		}
		target, err = s.target(p, row)
		return err
	})
	if errors.Is(err, plxerr.Sentinel(plxerr.ResourceNotFound)) {
		return nil // deleted since
	}
	if err != nil {
		return err
	}
	profile, failed := s.measure(ctx, organizationID, target, lim, answers)
	if ctx.Err() != nil {
		return ctx.Err() //nolint:wrapcheck // the process stops; the queue tries again
	}
	status, code, message := Passed, "", ""
	if failed != nil {
		status, code, message = Failed, "", "the test could not run; the log of the ai role says why"
		var known *plxerr.Error
		if errors.As(failed, &known) {
			code, message = known.Code.String(), known.Message
		}
	}
	measured, err := json.Marshal(profile)
	if err != nil {
		return fmt.Errorf("setup: %w", err)
	}
	return s.inTx(ctx, organizationID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		if err := q.FinishAIModelTest(ctx, dbgen.FinishAIModelTestParams{
			ID: id, TestStatus: string(status), TestCode: code, TestMessage: message, Profile: measured,
		}); err != nil {
			return failure(err, "AI model")
		}
		return nil
	})
}

// measure asks a model what it can do.
func (s *Service) measure(ctx context.Context, organizationID string, t Target, lim limits.Set, answers json.RawMessage) (provider.Profile, error) {
	client, done, err := s.Connect(ctx, organizationID, t, lim)
	if err != nil {
		return provider.Profile{}, err
	}
	defer done()
	return provider.Probe(ctx, client, t.Model, answers) //nolint:wrapcheck // a domain error
}
