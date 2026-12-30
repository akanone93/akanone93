// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop

import (
	"context"
	"encoding/json"
	"fmt"
	"maps"

	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/frame"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Completer sends a conversation to a model; provider.Client is one.
type Completer interface {
	Complete(ctx context.Context, req provider.Request, onText func(string)) (provider.Response, error)
}

// Check returns the diagnostics of a project given in the Git layout.
type Check func(files map[string][]byte) plxerr.Diagnostics

// Model is the model a request goes to.
type Model struct {
	Name    string
	Profile provider.Profile
	// ContextTokens is the size of its context window; zero when unknown.
	ContextTokens int
}

// Request is what a person asks.
type Request struct {
	Task   prompts.Task
	Prompt string
	Images []provider.Image
	// Files is the draft in the Git layout.
	Files map[string][]byte
	Focus brief.Focus
	// Earlier is what the request refines; nil for a request of its own.
	Earlier *Earlier
	Model   Model
	// Answers are the ones an interrupted run has already received. The run
	// comes to the same state again without asking for them, provided that
	// it starts from the same draft.
	Answers []provider.Response
}

// Earlier is a proposal that a person wants changed. The run starts from the
// draft with its changes, as far as they still fit, and returns all changes
// from the draft, so that the new proposal takes its place.
type Earlier struct {
	// Prompts are what the person asked before, the first one first.
	Prompts []string
	Changes []ops.Change
}

// Stage is what a run is doing.
type Stage string

// The stages, for the progress a person sees.
const (
	// StageThinking: the model was asked and has not answered yet.
	StageThinking Stage = "thinking"
	// StageReading: the model asked for the details of Items.
	StageReading Stage = "reading"
	// StageWriting: an operation of the answer arrived and was applied.
	StageWriting Stage = "writing"
	// StageChecking: the answer is complete and the compiler checks it.
	StageChecking Stage = "checking"
	// StageRepairing: Findings problems were sent back, for the Attempt-th
	// time.
	StageRepairing Stage = "repairing"
)

// Progress says how far a run is.
type Progress struct {
	Stage    Stage
	Items    []string
	Attempt  int
	Findings int
	// Applied counts the operations applied so far. Project is the project
	// with them, and Touched the paths of the documents that changed since
	// the last report; both are only valid during the call.
	Applied int
	Project *ops.Project
	Touched []string
}

// Result is what a run came to.
type Result struct {
	// Changes turn the draft into what the model made of it; Summary is the
	// model's account of it. No changes means that it had nothing to do.
	Changes []ops.Change
	Summary string
	// Warnings are the compiler's new findings that are no errors.
	Warnings plxerr.Diagnostics
	// Errors are what was left when the attempts were used up.
	Errors plxerr.Diagnostics
	// PromptVersion says exactly what the model was told.
	PromptVersion string
	Usage         provider.Usage
	// Calls, Questions and Repairs count the calls to the model, its
	// questions, and the times its answer was sent back.
	Calls, Questions, Repairs int
}

// Hooks watch a run. Each may be nil.
type Hooks struct {
	// Progress is told how far the run is.
	Progress func(Progress)
	// Answer gets every new answer of the model as soon as it is complete, to
	// be stored for Request.Answers. An error ends the run.
	Answer func(provider.Response) error
}

// Runner runs requests. It is immutable and safe for concurrent use.
type Runner struct {
	schemas *ops.Schemas
	prompts *prompts.Prompts
	answers json.RawMessage
	// mint creates identifiers.
	mint func() (string, error)
}

// New returns a runner. mint creates the identifiers of new entities, as
// UUIDv7.
func New(mint func() (string, error)) (*Runner, error) {
	schemas, err := ops.NewSchemas()
	if err != nil {
		return nil, fmt.Errorf("loop: %w", err)
	}
	f, err := frame.New()
	if err != nil {
		return nil, fmt.Errorf("loop: %w", err)
	}
	p, err := prompts.New(f)
	if err != nil {
		return nil, fmt.Errorf("loop: %w", err)
	}
	return &Runner{schemas: schemas, prompts: p, answers: schema.AnswerSchema(), mint: mint}, nil
}

// Version names exactly what a task tells a model.
func (r *Runner) Version(task prompts.Task) string { return r.prompts.Version(task) }

// Project parses the files of a draft, to apply a proposal to it.
func (r *Runner) Project(files map[string][]byte, lim limits.Set) (*ops.Project, error) {
	return ops.NewProject(r.schemas, files, lim) //nolint:wrapcheck // names its own failures
}

// AnswerSchema returns the JSON Schema every answer follows, for testing what
// a model can do with it.
func (r *Runner) AnswerSchema() json.RawMessage { return r.answers }

// Run runs a request. The result is never nil: it says what was consumed also
// when an error is returned.
func (r *Runner) Run(ctx context.Context, model Completer, check Check, lim limits.Set, req Request, hooks Hooks) (*Result, error) {
	run := &run{
		runner: r, model: model, check: check, lim: lim, req: req, hooks: hooks,
		result: &Result{PromptVersion: r.prompts.Version(req.Task)}, known: map[string]bool{},
	}
	return run.result, run.do(ctx)
}

// NewCheck returns a check with the compiler's validators, the same that
// judge a person's draft (AI-002). It builds nothing to ship.
func NewCheck(opts compiler.Options) Check {
	opts.Draft, opts.ValidateOnly = true, true
	return func(files map[string][]byte) plxerr.Diagnostics {
		return compiler.Compile(filesystem(files), opts).Diagnostics
	}
}

// edited returns the files of the draft with the changes of a project.
func edited(files map[string][]byte, base, p *ops.Project) (map[string][]byte, error) {
	written, removed, err := p.Changed(base)
	if err != nil {
		return nil, fmt.Errorf("loop: %w", err)
	}
	out := maps.Clone(files)
	maps.Copy(out, written)
	for _, file := range removed {
		delete(out, file)
	}
	return out, nil
}
