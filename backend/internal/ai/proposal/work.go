// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/ai/usage"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// work asks the models. The result is nil when none was asked.
func (j *job) work(ctx context.Context) (*loop.Result, error) {
	person, err := j.person(ctx)
	if err != nil {
		return nil, err
	}
	d, err := j.s.draft(ctx, person, storage.ID(j.row.AppID))
	if err != nil {
		return nil, err
	}
	req, err := j.request(ctx, person, d)
	if err != nil {
		return nil, err
	}
	targets, err := j.targets(ctx)
	if err != nil {
		return nil, err
	}
	report := newReporter(j.s, j.org, storage.ID(j.row.ID))
	// A run that was interrupted goes on with the model that answered.
	first := max(0, slices.IndexFunc(targets, func(t setup.Target) bool { return bytes.Equal(j.fingerprint(req, d, t), j.row.Draft) }))
	for i, t := range targets[first:] {
		result, err := j.ask(ctx, t, req, d, report)
		if err == nil || first+i == len(targets)-1 || !unavailable(err) || ctx.Err() != nil {
			return result, err
		}
		j.s.o.Log.WarnContext(ctx, "an AI provider is not available; the request goes to the model that takes over",
			slog.String("provider", t.Provider), slog.String("model", t.Model), slog.Any("error", err))
	}
	return nil, errors.New("proposal: no model does the task") // Targets returns at least one
}

// unavailable reports whether another provider may do what this one could
// not.
func unavailable(err error) bool {
	code, _ := plxerr.CodeOf(err)
	return code == plxerr.AIProviderUnreachable || code == plxerr.AICredentialRefused || code == plxerr.AIProviderRateLimited
}

// person resolves what the person may do now: rights that were taken away
// since the request was made are not used.
func (j *job) person(ctx context.Context) (auth.Principal, error) {
	id := storage.ID(j.row.UserID)
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		active, err := q.IsUserActive(ctx, j.row.UserID)
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		if !active {
			return plxerr.New(plxerr.PermissionDenied, "the account that asked is disabled")
		}
		return nil
	})
	if err != nil {
		return auth.Principal{}, err
	}
	p, err := j.s.o.People.Resolve(ctx, auth.Identity{Kind: auth.KindUser, ID: id, UserID: id}, j.org)
	if err != nil {
		return auth.Principal{}, err //nolint:wrapcheck // a domain error
	}
	return p, allowed(p, storage.ID(j.row.AppID), storage.ID(j.row.PluginID))
}

// request puts together what the model is asked, except for the model.
func (j *job) request(ctx context.Context, person auth.Principal, d *draft) (loop.Request, error) {
	req := loop.Request{
		Task: prompts.Task(j.row.Task), Prompt: j.row.Prompt, Files: d.files, Focus: brief.Focus{Nodes: j.row.Nodes},
	}
	if j.row.PluginID.Valid {
		plugin, err := j.s.o.Drafts.GetPlugin(ctx, person, storage.ID(j.row.PluginID))
		if err != nil {
			return req, err //nolint:wrapcheck // a domain error
		}
		req.Focus.Plugin = plugin.Key
	}
	if j.row.Document != "" {
		if req.Focus.Document = d.id(j.row.Document); req.Focus.Document == "" {
			return req, plxerr.New(plxerr.ResourceNotFound, "the document %s was removed or renamed; ask again", j.row.Document)
		}
	}
	if !j.row.Follows.Valid {
		return req, nil
	}
	var err error
	req.Earlier, err = j.earlier(ctx)
	return req, err
}

// earlier reads the proposal the request refines, with what the person asked
// for before.
func (j *job) earlier(ctx context.Context) (*loop.Earlier, error) {
	out := &loop.Earlier{}
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		for id := j.row.Follows; id.Valid; {
			row, err := q.GetAIProposal(ctx, id)
			if errors.Is(err, pgx.ErrNoRows) {
				break
			}
			if err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			if len(out.Prompts) == 0 {
				if out.Changes, err = ops.ParseChanges(row.Changes); err != nil {
					return fmt.Errorf("proposal: %w", err)
				}
			}
			out.Prompts = append(out.Prompts, row.Prompt)
			id = row.Follows
		}
		return nil
	})
	if err == nil && len(out.Prompts) == 0 {
		err = plxerr.New(plxerr.AIProposalClosed, "the proposal to refine is gone; ask again")
	}
	slices.Reverse(out.Prompts)
	return out, err
}

// targets returns the models of the task under the policy in force now.
func (j *job) targets(ctx context.Context) ([]setup.Target, error) {
	var out []setup.Target
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) (err error) {
		out, err = j.s.o.Models.Targets(ctx, tx, j.org, prompts.Task(j.row.Task))
		return err //nolint:wrapcheck // a domain error
	})
	return out, err
}

// fingerprint identifies everything that decides what a model is shown.
// Stored answers mean what they say only together with it: they name parts
// of the project by the short names the model was given.
func (j *job) fingerprint(req loop.Request, d *draft, t setup.Target) []byte {
	h := sha256.New()
	write(h, j.s.o.Version, j.s.o.Runner.Version(req.Task), t.ModelID, t.Model, t.ContextTokens)
	for _, key := range []limits.Key{limits.AiConversationBytes, limits.AiOutputTokens, limits.AiNeedRounds, limits.DocumentJSONDepth} {
		write(h, key, j.lim.Get(key))
	}
	if req.Earlier != nil {
		write(h, len(req.Earlier.Prompts), storage.ID(j.row.Follows))
	}
	d.digest(h)
	return h.Sum(nil)
}

// ask runs the request with one model.
func (j *job) ask(ctx context.Context, t setup.Target, req loop.Request, d *draft, report *reporter) (*loop.Result, error) {
	print := j.fingerprint(req, d, t)
	answers, err := j.resume(ctx, print)
	if err != nil {
		return nil, err
	}
	client, done, err := j.s.o.Models.Connect(ctx, j.org, t, j.lim)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	defer done()
	req.Answers = answers
	req.Model = loop.Model{Name: t.Model, Profile: t.Profile, ContextTokens: t.ContextTokens}
	result, err := j.s.o.Runner.Run(ctx, &metered{job: j, target: t, client: client}, j.s.o.Check(j.lim), j.lim, req, loop.Hooks{
		Progress: func(p loop.Progress) { report.progress(ctx, p) },
		Answer:   func(r provider.Response) error { return j.keepAnswer(ctx, r) },
	})
	if err != nil {
		return result, fmt.Errorf("proposal: %w", err)
	}
	return result, nil
}

// resume returns the stored answers when they fit, and otherwise starts
// anew.
func (j *job) resume(ctx context.Context, print []byte) ([]provider.Response, error) {
	var out []provider.Response
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		if !bytes.Equal(print, j.row.Draft) {
			if err := q.DeleteAIAnswers(ctx, j.row.ID); err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			if err := q.SetAIProposalDraft(ctx, dbgen.SetAIProposalDraftParams{ID: j.row.ID, Draft: print}); err != nil {
				return fmt.Errorf("proposal: %w", err)
			}
			return nil
		}
		rows, err := q.ListAIAnswers(ctx, j.row.ID)
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		for _, row := range rows {
			var r provider.Response
			if err := json.Unmarshal(row, &r); err != nil {
				return fmt.Errorf("proposal: a stored answer: %w", err)
			}
			out = append(out, r)
		}
		return nil
	})
	j.answers = int32(len(out)) //nolint:gosec // bounded by the calls of one request
	return out, err
}

// keepAnswer stores an answer, so that another process can go on from it.
func (j *job) keepAnswer(ctx context.Context, r provider.Response) error {
	data, err := json.Marshal(r)
	if err != nil {
		return fmt.Errorf("proposal: %w", err)
	}
	return j.s.inTx(ctx, j.org, "", func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		if err := q.AddAIAnswer(ctx, dbgen.AddAIAnswerParams{
			ProposalID: j.row.ID, OrganizationID: j.row.OrganizationID, Sequence: j.answers, Answer: data,
		}); err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		j.answers++
		return nil
	})
}

// metered is a model whose use is counted and held to the quotas (AI-041).
type metered struct {
	job    *job
	target setup.Target
	client loop.Completer
}

// Complete asks the model if the quota allows it, and counts what it took,
// also when the answer broke off.
func (m *metered) Complete(ctx context.Context, req provider.Request, onText func(string)) (provider.Response, error) {
	j := m.job
	user := storage.ID(j.row.UserID)
	err := j.s.inTx(ctx, j.org, "", func(ctx context.Context, tx pgx.Tx, _ *dbgen.Queries) error {
		return usage.AllowCall(ctx, tx, j.org, user, j.lim, j.s.o.Now()) //nolint:wrapcheck // a domain error
	})
	if err != nil {
		return provider.Response{}, err
	}
	begun := time.Now()
	resp, failure := m.client.Complete(ctx, req, onText)
	j.s.o.Called(time.Since(begun), resp.Usage, failure)
	if failure != nil && resp.Usage == (provider.Usage{}) {
		return resp, failure //nolint:wrapcheck // a domain error
	}
	// What was used was used, whether or not the request goes on.
	count, done := context.WithTimeout(context.WithoutCancel(ctx), closing)
	defer done()
	if err := m.count(count, user, resp.Usage); err != nil {
		return resp, errors.Join(failure, err)
	}
	return resp, failure //nolint:wrapcheck // a domain error
}

// count adds a call to the request and to the person's use.
func (m *metered) count(ctx context.Context, user string, u provider.Usage) error {
	j := m.job
	return j.s.inTx(ctx, j.org, "", func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if err := q.AddAIProposalCall(ctx, dbgen.AddAIProposalCallParams{
			ID: j.row.ID, Provider: m.target.Provider, Model: m.target.Model, Local: m.target.Local,
			InputTokens: int64(u.InputTokens), OutputTokens: int64(u.OutputTokens), CachedTokens: int64(u.CachedTokens), Guessed: u.Estimated,
		}); err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		use := usage.Use{
			UserID: user, Task: prompts.Task(j.row.Task), Provider: m.target.Provider, Model: m.target.Model, Calls: 1, Tokens: u,
		}
		if !j.counted {
			use.Requests = 1
		}
		if err := usage.Add(ctx, tx, j.org, j.s.o.Now(), use); err != nil {
			return err //nolint:wrapcheck // names its own failures
		}
		j.counted = true
		return nil
	})
}
