// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/riverqueue/river"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/buildinfo"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/egress"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/jobs"
	"github.com/nightCode42/plux3/backend/internal/observability"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// AIParts are the services of AI generation (AI-001 to AI-006, ADR-0134).
// Every process with a database has them: the api role serves people, the
// worker role sweeps, and the ai role, which alone has a way to a model,
// runs the requests.
type AIParts struct {
	Setup     *setup.Service
	Proposals *proposal.Service
	// answers is the JSON Schema a model is asked to follow.
	answers json.RawMessage
}

// buildAI builds them. They are nil where the shared cache cannot carry the
// progress of a request.
func (k *serviceKit) buildAI(svc *Services) (*AIParts, error) {
	logs, okLogs := k.shared.(cache.Logs)
	notices, okNotices := k.shared.(cache.Notifier)
	if !okLogs || !okNotices {
		return nil, nil //nolint:nilnil // the process has none
	}
	models, err := setup.New(setup.Options{
		DB: k.db, Audit: k.log, IDs: k.gen, Crypter: k.backend, Enabled: k.cfg.AI.Enabled, Local: k.cfg.Egress.AI.LocalModel,
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			return svc.Tenancy.Effective(ctx, tx, org, "", "") //nolint:wrapcheck // a domain error
		},
		QueueTest: func(ctx context.Context, tx pgx.Tx, org, model string) error {
			return k.work.Queue.insert(ctx, tx, aiModelTestJob{OrganizationID: org, ModelID: model}, jobs.QueueAI)
		},
		Transport: k.work.ModelTransport,
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	runner, err := loop.New(k.gen.New)
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	version := buildinfo.Get().Version
	finished, called := aiMetrics(k.work.Metrics)
	proposals, err := proposal.New(proposal.Options{
		DB: k.db, Audit: k.log, IDs: k.gen, Drafts: svc.Documents, People: svc.Auth, Models: models, Runner: runner, Version: version,
		Check: func(lim limits.Set) loop.Check {
			opts := compiler.DefaultOptions()
			opts.Limits, opts.Mode, opts.Version, opts.Draft = lim, compiler.Development, version, true
			return loop.NewCheck(opts)
		},
		Limits: func(ctx context.Context, tx pgx.Tx, org, app string) (limits.Set, error) {
			return svc.Tenancy.Effective(ctx, tx, org, app, "") //nolint:wrapcheck // a domain error
		},
		Retention: time.Duration(k.cfg.Retention.AIProposalDays) * 24 * time.Hour,
		Logs:      logs, Notifier: notices,
		Queue: func(ctx context.Context, tx pgx.Tx, org, id string) error {
			return k.work.Queue.insert(ctx, tx, aiRequestJob{OrganizationID: org, ProposalID: id}, jobs.QueueAI)
		},
		Finished: finished, Called: called, Log: k.work.Log,
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return &AIParts{Setup: models, Proposals: proposals, answers: runner.AnswerSchema()}, nil
}

// modelTransport is the ai role's way to a provider: a tunnel through the
// egress role, which decides whether the host may be reached (ADR-0134).
func modelTransport(cfg *config.Config) (func(host string) http.RoundTripper, error) {
	t := cfg.AI.InternalTLS
	identity, err := httpx.InternalClientTLS(httpx.InternalTLSOptions{CAFile: t.CAFile, CertFile: t.CertFile, KeyFile: t.KeyFile})
	if err != nil {
		return nil, fmt.Errorf("server: ai: %w", err)
	}
	dialer := &egress.Dialer{Addr: cfg.AI.EgressAddr, TLS: identity}
	return func(host string) http.RoundTripper { return dialer.ModelTransport(host) }, nil
}

// aiMetrics returns what tells the metrics of requests and of calls; both are
// nil without metrics.
func aiMetrics(m *observability.Metrics) (finished func(proposal.Outcome), called func(time.Duration, provider.Usage, error)) {
	if m == nil {
		return nil, nil
	}
	finished = func(o proposal.Outcome) { m.AIRequest(string(o.Task), aiResult(o), o.Took, o.Repairs) }
	called = func(took time.Duration, u provider.Usage, err error) {
		m.AICall(err == nil, took, u.InputTokens, u.CachedTokens, u.OutputTokens)
	}
	return finished, called
}

// aiResult names how a request ended: its status, or the lower-case reason of
// the error. Both are closed sets.
func aiResult(o proposal.Outcome) string {
	if o.Status != proposal.Failed {
		return string(o.Status)
	}
	code, err := plxerr.ParseCode(o.Code)
	if err != nil {
		return string(o.Status)
	}
	def, _ := plxerr.Lookup(code)
	return strings.ToLower(string(def.Reason))
}

// aiRequestJob runs one request to a model (AI-006).
type aiRequestJob struct {
	OrganizationID string `json:"organizationId"`
	ProposalID     string `json:"proposalId"`
}

// Kind names the job.
func (aiRequestJob) Kind() string { return "ai.request" }

// aiRequestWorker runs requests.
type aiRequestWorker struct {
	river.WorkerDefaults[aiRequestJob]
	proposals *proposal.Service
}

// Work runs one request, or puts it off when it cannot run yet.
func (w *aiRequestWorker) Work(ctx context.Context, job *river.Job[aiRequestJob]) error {
	return snoozeLater(w.proposals.Run(ctx, job.Args.OrganizationID, job.Args.ProposalID))
}

// snoozeLater puts a job off when its request asks for it. Waiting is not
// failing: it uses up no attempt of the job.
func snoozeLater(err error) error {
	if later, ok := errors.AsType[proposal.Later](err); ok {
		return river.JobSnooze(later.After) //nolint:wrapcheck // River recognises a snooze by its type
	}
	return err //nolint:wrapcheck // names its own failures
}

// aiModelTestJob measures what a model can do (AI-002). OrganizationID is
// empty for a model of the installation.
type aiModelTestJob struct {
	OrganizationID string `json:"organizationId"`
	ModelID        string `json:"modelId"`
}

// Kind names the job.
func (aiModelTestJob) Kind() string { return "ai.model_test" }

// aiModelTestWorker measures models.
type aiModelTestWorker struct {
	river.WorkerDefaults[aiModelTestJob]
	parts *AIParts
}

// Work measures one model.
func (w *aiModelTestWorker) Work(ctx context.Context, job *river.Job[aiModelTestJob]) error {
	return w.parts.Setup.RunTest(ctx, job.Args.OrganizationID, job.Args.ModelID, w.parts.answers) //nolint:wrapcheck // names its own failures
}

// addAIWorkers registers the jobs of the queue "ai". Every process that runs
// jobs knows their kinds, because the elected leader discards an interrupted
// job of a kind it does not know; only the ai role takes them.
func addAIWorkers(workers *jobs.Workers, parts *AIParts) {
	if parts == nil {
		return
	}
	jobs.AddWorker(workers, &aiRequestWorker{proposals: parts.Proposals})
	jobs.AddWorker(workers, &aiModelTestWorker{parts: parts})
}

// aiComponent hands running requests back to the queue when the process
// stops. It stops before the job client, which waits for the jobs.
type aiComponent struct{ proposals *proposal.Service }

// Name identifies the component.
func (aiComponent) Name() string { return "ai" }

// Start does nothing: the job client brings the requests.
func (aiComponent) Start(context.Context) error { return nil }

// Stop gives the requests back.
func (c aiComponent) Stop(context.Context) error {
	c.proposals.Close()
	return nil
}
