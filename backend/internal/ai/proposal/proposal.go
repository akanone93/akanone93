// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Status is where a request is in its life.
type Status string

// The states of a request. Expired is not stored: it is a proposal whose
// time is up and that the next sweep deletes.
const (
	Queued    Status = "queued"
	Running   Status = "running"
	Ready     Status = "ready"
	Failed    Status = "failed"
	Cancelled Status = "cancelled"
	Applied   Status = "applied"
	Rejected  Status = "rejected"
	Replaced  Status = "replaced"
	Expired   Status = "expired"
)

// Active reports whether a request has not ended yet.
func (s Status) Active() bool { return s == Queued || s == Running }

// Proposal is a request and what the model made of it.
type Proposal struct {
	ID, AppID, PluginID string
	UserID              string
	Task                prompts.Task
	Prompt              string
	// Document is the path of the document that was open, Nodes what was
	// selected in it.
	Document string
	Nodes    []string
	// Follows is the proposal this one refines.
	Follows string
	Status  Status

	Provider, Model string
	Local           bool
	PromptVersion   string
	Calls, Repairs  int
	Usage           provider.Usage

	Summary  string
	Changes  []ops.Change
	Warnings plxerr.Diagnostics
	// ErrorCode and ErrorMessage say why a request failed, Errors what was
	// left to repair.
	ErrorCode, ErrorMessage string
	Errors                  plxerr.Diagnostics
	// Accepted are the changes a person accepted.
	Accepted []int32

	CreatedAt, FinishedAt, DecidedAt, ExpiresAt time.Time
}

// Drafts is what proposals need of the document service.
type Drafts interface {
	GetPlugin(ctx context.Context, p auth.Principal, pluginID string) (document.Plugin, error)
	GetDocument(ctx context.Context, p auth.Principal, appID, pluginID, path string) (document.Document, error)
	ListAppDocuments(ctx context.Context, p auth.Principal, appID, afterPath string, size int32, content bool) ([]document.Document, error)
	ApplyChangeSetThen(ctx context.Context, p auth.Principal, appID string, tag document.Tag, drafts []document.ChangeSetDraft,
		then func(context.Context, pgx.Tx) error) ([]document.DraftWritten, error)
}

// People resolves what a person may do now.
type People interface {
	Resolve(ctx context.Context, id auth.Identity, organizationID string) (auth.Principal, error)
}

// Models finds the models of a task and connects to them.
type Models interface {
	Targets(ctx context.Context, tx pgx.Tx, organizationID string, task prompts.Task) ([]setup.Target, error)
	Connect(ctx context.Context, organizationID string, t setup.Target, lim limits.Set) (*provider.Client, func(), error)
}

// IDs generates identifiers.
type IDs interface{ New() (string, error) }

// Options configures a Service.
type Options struct {
	DB     *storage.DB
	Audit  *audit.Log
	IDs    IDs
	Drafts Drafts
	People People
	Models Models
	// Runner runs requests; its schemas also apply proposals.
	Runner *loop.Runner
	// Check returns the compiler's check under an app's limits.
	Check func(limits.Set) loop.Check
	// Limits returns the limits in force for an app, or without one for the
	// organisation.
	Limits func(ctx context.Context, tx pgx.Tx, organizationID, appID string) (limits.Set, error)
	// Retention is how long a proposal is kept (retention.aiProposalDays).
	Retention time.Duration
	// Logs and Notifier carry the progress from the ai role to the api role.
	// They may lose it: the result is in the database.
	Logs     cache.Logs
	Notifier cache.Notifier
	// Queue queues a request in the caller's transaction. A request may be
	// queued twice: Run finds out which job has it.
	Queue func(ctx context.Context, tx pgx.Tx, organizationID, id string) error
	// Version is the server's: another version may show a model something
	// else, so it does not go on from the answers of this one.
	Version string
	// Finished is told of every request that ended, Called of every call to a
	// provider; nil tells nobody.
	Finished func(Outcome)
	Called   func(took time.Duration, used provider.Usage, err error)
	Log      *slog.Logger
	// Now, Lease and Poll are for tests; zero values are the real ones.
	Now         func() time.Time
	Lease, Poll time.Duration
}

// Outcome is how a request ended, for the metrics.
type Outcome struct {
	Task   prompts.Task
	Status Status
	// Code is the error's, when the request failed.
	Code string
	// Took is the time since the person asked.
	Took    time.Duration
	Repairs int
}

// Service keeps proposals. It is safe for concurrent use.
type Service struct {
	o Options
	// stop is closed when the process stops: running requests go back to the
	// queue.
	stop     chan struct{}
	stopOnce sync.Once
}

const (
	// lease is how long a process may be silent before another one takes its
	// request over. It renews three times as often.
	lease = 30 * time.Second
	// poll is how often a watcher looks at the database: the progress log is
	// faster, but may lose an entry.
	poll = 2 * time.Second
)

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Drafts == nil || o.People == nil || o.Models == nil || o.Runner == nil ||
		o.Check == nil || o.Limits == nil || o.Logs == nil || o.Notifier == nil || o.Queue == nil || o.Retention <= 0 {
		return nil, errors.New("proposal: an option is missing")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Lease <= 0 {
		o.Lease = lease
	}
	if o.Poll <= 0 {
		o.Poll = poll
	}
	if o.Finished == nil {
		o.Finished = func(Outcome) {}
	}
	if o.Called == nil {
		o.Called = func(time.Duration, provider.Usage, error) {}
	}
	if o.Log == nil {
		o.Log = slog.Default()
	}
	return &Service{o: o, stop: make(chan struct{})}, nil
}

// Close gives the requests that run here back to the queue, so that another
// process goes on with them. It does not wait: the job queue does.
func (s *Service) Close() { s.stopOnce.Do(func() { close(s.stop) }) }

// inTx runs f in a transaction of an organisation, for a person if there is
// one.
func (s *Service) inTx(ctx context.Context, organizationID, userID string, f func(context.Context, pgx.Tx, *dbgen.Queries) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID, UserID: userID}, //nolint:wrapcheck // InTx wraps its own failures
		func(ctx context.Context, tx pgx.Tx) error { return f(ctx, tx, dbgen.New(tx)) })
}

// proposal converts a stored request.
func (s *Service) proposal(row dbgen.AiProposal) (Proposal, error) {
	p := Proposal{
		ID: storage.ID(row.ID), AppID: storage.ID(row.AppID), PluginID: storage.ID(row.PluginID), UserID: storage.ID(row.UserID),
		Task: prompts.Task(row.Task), Prompt: row.Prompt, Document: row.Document, Nodes: row.Nodes, Follows: storage.ID(row.Follows),
		Status: Status(row.Status), Provider: row.Provider, Model: row.Model, Local: row.Local, PromptVersion: row.PromptVersion,
		Calls: int(row.Calls), Repairs: int(row.Repairs), Summary: row.Summary,
		Usage: provider.Usage{
			InputTokens: int(row.InputTokens), OutputTokens: int(row.OutputTokens), CachedTokens: int(row.CachedTokens), Estimated: row.Estimated,
		},
		ErrorCode: row.ErrorCode, ErrorMessage: row.ErrorMessage, Accepted: row.Accepted,
		CreatedAt: storage.Time(row.CreatedAt), FinishedAt: storage.Time(row.FinishedAt),
		DecidedAt: storage.Time(row.DecidedAt), ExpiresAt: storage.Time(row.ExpiresAt),
	}
	if p.Status == Ready && !s.o.Now().Before(p.ExpiresAt) {
		p.Status = Expired
	}
	var err error
	if p.Changes, err = ops.ParseChanges(row.Changes); err != nil {
		return Proposal{}, fmt.Errorf("proposal: %w", err)
	}
	for data, into := range map[*[]byte]*plxerr.Diagnostics{&row.Warnings: &p.Warnings, &row.Diagnostics: &p.Errors} {
		if err := json.Unmarshal(*data, into); err != nil {
			return Proposal{}, fmt.Errorf("proposal: %w", err)
		}
	}
	return p, nil
}

// parseID validates an identifier from a caller.
func parseID(s, what string) (pgtype.UUID, error) {
	id, err := storage.UUID(s)
	if err != nil {
		return pgtype.UUID{}, plxerr.New(plxerr.InvalidFormat, "the %s identifier is not valid", what)
	}
	return id, nil
}

// allowed checks that a person may have a model change a plugin, or for an
// empty pluginID the app's own documents: with ai.use, and with the
// permission of the edit itself and of reading the project the model is
// shown, so that AI widens nobody's rights, nor a token's. A model serves
// people who are authoring; nothing else may call one (AI-044).
func allowed(p auth.Principal, appID, pluginID string) error {
	if p.UserID == "" || p.Kind != auth.KindUser && p.Kind != auth.KindToken {
		return plxerr.New(plxerr.AINotAllowed, "AI serves people who are developing an app; a machine's credential cannot use it")
	}
	edit := auth.PluginEdit
	if pluginID == "" {
		edit = auth.AppManage
	}
	for _, want := range []auth.Permission{auth.AIUse, auth.PluginRead, edit} {
		if err := p.AuthorizeApp(want, appID); err != nil {
			return err //nolint:wrapcheck // a domain error
		}
	}
	return nil
}

// mayAsk is the first check of a call that names a request: who may use AI
// on no app at all is refused before anything is read. The call then checks
// the request's app.
func mayAsk(p auth.Principal) error {
	for _, perms := range p.AppPermissions {
		if slices.Contains(perms, auth.AIUse) {
			return nil
		}
	}
	return p.Authorize(auth.AIUse) //nolint:wrapcheck // a domain error
}

// mine reads a request of the caller. Those of others are reported as not
// found: a prompt is its author's.
func (*Service) mine(ctx context.Context, q *dbgen.Queries, p auth.Principal, id string) (dbgen.AiProposal, error) {
	if err := mayAsk(p); err != nil {
		return dbgen.AiProposal{}, err
	}
	uid, err := parseID(id, "proposal")
	if err != nil {
		return dbgen.AiProposal{}, err
	}
	row, err := q.GetAIProposal(ctx, uid)
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return dbgen.AiProposal{}, fmt.Errorf("proposal: %w", err)
	}
	if err != nil || p.UserID == "" || storage.ID(row.UserID) != p.UserID {
		return dbgen.AiProposal{}, plxerr.New(plxerr.ResourceNotFound, "no such proposal")
	}
	return row, p.AuthorizeApp(auth.AIUse, storage.ID(row.AppID)) //nolint:wrapcheck // a domain error
}

// Get returns a request of the caller.
func (s *Service) Get(ctx context.Context, p auth.Principal, id string) (Proposal, error) {
	var out Proposal
	err := s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		row, err := s.mine(ctx, q, p, id)
		if err != nil {
			return err
		}
		out, err = s.proposal(row)
		return err
	})
	return out, err
}

// List returns a page of the caller's requests in an app, newest first,
// without their changes.
func (s *Service) List(ctx context.Context, p auth.Principal, appID string, before storage.Cursor, size int32) ([]Proposal, error) {
	app, err := parseID(appID, "app")
	if err != nil {
		return nil, err
	}
	if err := p.AuthorizeApp(auth.AIUse, appID); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	user, err := parseID(p.UserID, "user")
	if err != nil {
		return nil, err
	}
	var out []Proposal
	err = s.inTx(ctx, p.OrganizationID, p.UserID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		rows, err := q.ListAIProposals(ctx, dbgen.ListAIProposalsParams{
			AppID: app, UserID: user, BeforeTime: storage.Timestamp(before.Time), BeforeID: before.AfterID(), PageSize: size,
		})
		if err != nil {
			return fmt.Errorf("proposal: %w", err)
		}
		for _, row := range rows {
			row.Changes, row.Diagnostics, row.Warnings = []byte("[]"), []byte("[]"), []byte("[]")
			p, err := s.proposal(row)
			if err != nil {
				return err
			}
			out = append(out, p)
		}
		return nil
	})
	return out, err
}
