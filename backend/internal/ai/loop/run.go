// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// run is one request on its way.
type run struct {
	runner *Runner
	model  Completer
	check  Check
	lim    limits.Set
	req    Request
	hooks  Hooks
	result *Result

	// base is the draft, start the project the model is shown: the draft, or
	// what an earlier proposal made of it. focus is what the request is about
	// in start.
	base    *ops.Project
	start   *ops.Project
	focus   brief.Focus
	aliases *ops.Aliases
	editor  *ops.Editor
	brief   *brief.Brief
	before  findings
	// known are the widgets, actions and types described so far.
	known map[string]bool
	// messages is the conversation, size its bytes.
	messages []provider.Message
	size     int
	// applied counts the operations applied, seen all of them.
	applied, seen int
	// attempts counts repairs and continued answers together, so that no
	// answer keeps a run going for ever.
	attempts int
}

// do runs the request.
func (r *run) do(ctx context.Context) error {
	if err := r.begin(); err != nil {
		return err
	}
	for {
		reply, err := r.ask(ctx)
		if err != nil {
			return err
		}
		var next string
		if reply.answer.kind == "need" {
			next, err = r.details(reply.answer.items)
		} else {
			next, err = r.judge(reply)
		}
		if err != nil || next == "" {
			return err
		}
		r.say(provider.RoleUser, next)
	}
}

// begin prepares the project and writes the first messages.
func (r *run) begin() error {
	if int64(len(r.req.Prompt)) > r.lim.Get(limits.AiPromptBytes) {
		return plxerr.New(plxerr.LimitExceeded, "the prompt has %d bytes, above the limit ai.promptBytes = %d", len(r.req.Prompt), r.lim.Get(limits.AiPromptBytes))
	}
	if compiler.HoldsSecret(r.req.Prompt) {
		return plxerr.New(plxerr.AISecretInText, "the prompt holds a text that looks like a credential, so nothing was sent to the model")
	}
	if err := r.checkImages(); err != nil {
		return err
	}
	var err error
	if r.base, err = ops.NewProject(r.runner.schemas, r.req.Files, r.lim); err != nil {
		return fmt.Errorf("loop: %w", err)
	}
	files, err := r.refine()
	if err != nil {
		return err
	}
	r.aliases = ops.NewAliases(r.start, r.runner.mint)
	r.editor = ops.NewEditor(r.start, r.aliases)
	budget, err := r.budget()
	if err != nil {
		return err
	}
	r.brief, err = brief.New(brief.Input{
		Project: r.start, Aliases: r.aliases, Files: files, Focus: r.focus, Budget: budget,
		Depth: int(r.lim.Get(limits.DocumentJSONDepth)),
	})
	if err != nil {
		return fmt.Errorf("loop: %w", err)
	}
	first, err := r.request()
	if err != nil {
		return err
	}
	r.before = count(r.check(r.req.Files))
	r.say(provider.RoleSystem, r.runner.prompts.System())
	r.say(provider.RoleUser, first)
	r.messages[1].Images = r.req.Images
	return nil
}

// refine applies the earlier proposal the request changes, finds what the
// request is about, and returns the files of the project the model is shown.
func (r *run) refine() (map[string][]byte, error) {
	files := r.req.Files
	r.start = r.base
	if r.req.Earlier != nil {
		r.start, _ = ops.Accept(r.base, r.req.Earlier.Changes, func(ops.Change) bool { return true })
		var err error
		if files, err = edited(files, r.base, r.start); err != nil {
			return nil, err
		}
	}
	return files, r.locate()
}

// locate finds the document the request is about and what is selected in it.
// A selection can be gone, after an earlier proposal as after another
// person's edit: then the whole document is meant.
func (r *run) locate() error {
	r.focus = r.req.Focus
	if r.focus.Document == "" && r.req.Earlier != nil && r.req.Task != prompts.Plugin {
		r.focus.Document = made(r.req.Earlier.Changes, r.req.Task)
	}
	if r.focus.Document == "" {
		return nil
	}
	d := r.start.ByID(r.focus.Document)
	if d == nil {
		return plxerr.New(plxerr.ResourceNotFound, "the document the request is about is gone")
	}
	r.focus.Nodes = slices.DeleteFunc(slices.Clone(r.focus.Nodes), func(id string) bool { return r.start.FileOf(id) != d.Path })
	if r.req.Task != prompts.Edit || len(r.focus.Nodes) > 0 {
		return nil
	}
	root, _ := d.Tree["root"].(map[string]any)
	id, _ := root["id"].(string)
	if id == "" {
		return plxerr.New(plxerr.InvalidFormat, "%s has nothing to select; ask for a change of the document instead", d.Path)
	}
	r.focus.Nodes = []string{id}
	return nil
}

// made returns the document a task created in an earlier proposal.
func made(changes []ops.Change, task prompts.Task) string {
	kind := schema.KindPage
	if task == prompts.Graph {
		kind = schema.KindActionGraph
	}
	for _, c := range changes {
		if place, ok := schema.PlaceOf(c.File); ok && place.Kind == kind && c.Op == ops.OpCreateDocument {
			return c.Node
		}
	}
	return ""
}

// checkImages holds the attached images to the limits and the model to its
// abilities.
func (r *run) checkImages() error {
	if n := int64(len(r.req.Images)); n > r.lim.Get(limits.AiImagesPerRequest) {
		return plxerr.New(plxerr.LimitExceeded, "the request has %d images, above the limit ai.imagesPerRequest = %d", n, r.lim.Get(limits.AiImagesPerRequest))
	}
	for _, image := range r.req.Images {
		if n := int64(len(image.Data)); n > r.lim.Get(limits.AiImageBytes) {
			return plxerr.New(plxerr.LimitExceeded, "an image has %d bytes, above the limit ai.imageBytes = %d", n, r.lim.Get(limits.AiImageBytes))
		}
	}
	if len(r.req.Images) > 0 && !r.req.Model.Profile.Images {
		return plxerr.New(plxerr.AIModelAbilityMissing, "the model %s does not read images", r.req.Model.Name)
	}
	return nil
}

// request writes the first message of the person.
func (r *run) request() (string, error) {
	overview, err := r.brief.Overview()
	if err != nil {
		return "", fmt.Errorf("loop: %w", err)
	}
	req := prompts.Request{
		Task: r.req.Task, Project: overview, Plugin: r.focus.Plugin, Locale: "en",
		Rounds: int(r.lim.Get(limits.AiNeedRounds)), Images: len(r.req.Images), Prompt: r.req.Prompt,
	}
	if r.req.Earlier != nil {
		req.Earlier = r.req.Earlier.Prompts
	}
	if app := r.start.Document("app.json"); app != nil {
		if locale, _ := app.Tree["defaultLocale"].(string); locale != "" {
			req.Locale = locale
		}
	}
	if d := r.start.ByID(r.focus.Document); d != nil {
		req.Document, req.Kind = r.aliases.Alias("n", d.ID()), string(d.Place.Kind)
	}
	for _, id := range r.focus.Nodes {
		req.Selection = append(req.Selection, r.aliases.Alias("n", id))
	}
	text, err := r.runner.prompts.Request(req)
	if err != nil {
		return "", fmt.Errorf("loop: %w", err)
	}
	return text, nil
}

// How the room for a conversation is shared.
const (
	// answerShare is the part of a context window kept free for an answer.
	answerShare = 4
	// briefShare is the part of the rest the project's overview may take;
	// what is left holds details, answers and findings.
	briefShare = 2
	// briefLeast and briefMost bound the overview in bytes: below, a model
	// knows too little of the project; above, it costs more than it helps.
	briefLeast, briefMost = 4_000, 160_000
	// tokenBytes is the size of a token the estimate counts with.
	tokenBytes = 3
)

// answerTokens is the most one answer may have.
func (r *run) answerTokens() int {
	tokens := int(r.lim.Get(limits.AiOutputTokens))
	if window := r.req.Model.ContextTokens; window > 0 {
		tokens = min(tokens, window/answerShare)
	}
	return tokens
}

// budget returns the bytes for the overview of the project.
func (r *run) budget() (int, error) {
	room := int(r.lim.Get(limits.AiConversationBytes))
	if window := r.req.Model.ContextTokens; window > 0 {
		room = min(room, (window-r.answerTokens())*tokenBytes)
	}
	room = (room - len(r.runner.prompts.System())) / briefShare
	if room < briefLeast {
		return 0, plxerr.New(plxerr.AIContextTooLarge, "the model %s has a context window of %d tokens; Plux needs at least %d", r.req.Model.Name,
			r.req.Model.ContextTokens, (len(r.runner.prompts.System())+briefShare*briefLeast)/tokenBytes*answerShare/(answerShare-1))
	}
	return min(room, briefMost), nil
}

// say adds a message to the conversation.
func (r *run) say(role provider.Role, text string) {
	r.messages = append(r.messages, provider.Message{Role: role, Text: text})
	r.size += len(text)
}

// reply is one answer of the model, its operations already applied.
type reply struct {
	answer answer
	// broken says why it could not be read; empty when it could.
	broken    string
	truncated bool
	applied   int
	problems  []ops.Problem
}

// ask sends the conversation and applies the operations of the answer while
// they arrive.
func (r *run) ask(ctx context.Context) (reply, error) {
	if int64(r.size) > r.lim.Get(limits.AiConversationBytes) || r.tooLong() {
		return reply{}, plxerr.New(plxerr.AIContextTooLarge, "the conversation with the model has grown to %d bytes, more than it can take", r.size)
	}
	r.progress(Progress{Stage: StageThinking})
	var out reply
	var failure error
	s := newScanner(int(r.lim.Get(limits.DocumentJSONDepth)))
	onText := func(piece string) {
		if failure == nil {
			failure = r.apply(s.feed(piece), &out)
		}
	}
	resp, err := r.complete(ctx, onText, &out)
	if err != nil {
		return reply{}, err
	}
	if failure != nil {
		return reply{}, failure
	}
	out.truncated = resp.Truncated
	if out.answer, err = s.finish(); err != nil {
		out.broken = err.Error()
	}
	r.say(provider.RoleAssistant, s.text())
	return out, nil
}

// complete returns the next answer: a stored one, or the model's.
func (r *run) complete(ctx context.Context, onText func(string), out *reply) (provider.Response, error) {
	if r.result.Calls++; r.result.Calls <= len(r.req.Answers) {
		resp := r.req.Answers[r.result.Calls-1]
		r.result.Usage = r.result.Usage.Add(resp.Usage)
		onText(resp.Text)
		return resp, nil
	}
	resp, err := r.model.Complete(ctx, provider.Request{
		Model: r.req.Model.Name, Messages: r.messages, Format: r.req.Model.Profile.Format, Schema: r.runner.answers,
		MaxTokens: r.answerTokens(), Profile: r.req.Model.Profile,
	}, onText)
	r.result.Usage = r.result.Usage.Add(resp.Usage)
	if code, _ := plxerr.CodeOf(err); code == plxerr.AIProviderUnreachable && out.applied > 0 && ctx.Err() == nil {
		// The connection broke in the middle: what arrived still counts.
		resp.Truncated, err = true, nil
	}
	if err != nil {
		return resp, fmt.Errorf("loop: %w", err)
	}
	if r.hooks.Answer != nil {
		if err := r.hooks.Answer(resp); err != nil {
			return resp, fmt.Errorf("loop: keep the answer: %w", err)
		}
	}
	return resp, nil
}

// tooLong reports whether the conversation and an answer exceed the model's
// context window.
func (r *run) tooLong() bool {
	window := r.req.Model.ContextTokens
	return window > 0 && provider.EstimateTokens(r.size)+r.answerTokens() > window
}

// apply applies operations as they arrive.
func (r *run) apply(operations []any, out *reply) error {
	for _, op := range operations {
		r.seen++
		if most := r.lim.Get(limits.AiOperationsPerProposal); int64(r.seen) > most {
			return plxerr.New(plxerr.LimitExceeded, "the model answered with more operations than the limit ai.operationsPerProposal = %d", most)
		}
		out.applied++
		problems, err := r.editor.Apply([]any{op})
		if err != nil {
			return fmt.Errorf("loop: %w", err)
		}
		if len(problems) == 0 {
			r.applied++
			r.progress(Progress{Stage: StageWriting})
		}
		for _, p := range problems {
			p.Operation = out.applied
			out.problems = append(out.problems, p)
		}
	}
	return nil
}

// progress reports how far the run is.
func (r *run) progress(p Progress) {
	if r.hooks.Progress == nil {
		return
	}
	p.Applied, p.Project, p.Touched = r.applied, r.editor.Project(), r.editor.Touched()
	r.hooks.Progress(p)
}

// details answers a question of the model.
func (r *run) details(names []string) (string, error) {
	r.result.Questions++
	rounds := int(r.lim.Get(limits.AiNeedRounds))
	if r.result.Questions > rounds+1 {
		return "", plxerr.New(plxerr.AIOutputInvalid, "the model kept asking for details instead of answering")
	}
	r.progress(Progress{Stage: StageReading, Items: names})
	if len(names) > mostItems {
		names = names[:mostItems]
	}
	text, unknown, err := r.describe(names)
	if err != nil {
		return "", err
	}
	out, err := r.runner.prompts.Details(text, unknown, r.result.Questions >= rounds)
	if err != nil {
		return "", fmt.Errorf("loop: %w", err)
	}
	return out, nil
}

// mostItems bounds how many items one question asks for: nobody needs a
// quarter of the catalogue for one page.
const mostItems = 60

// describe writes the details of items of Plux and of the project.
func (r *run) describe(names []string) (text string, unknown []string, err error) {
	fixed, rest := r.runner.describe(names, r.known)
	own, unknown, err := r.brief.Details(r.editor.Project(), rest)
	if err != nil {
		return "", nil, fmt.Errorf("loop: %w", err)
	}
	return strings.TrimSpace(fixed + "\n" + own), unknown, nil
}

// judge checks a finished answer. It returns the message that sends it back,
// or nothing when the run is done.
func (r *run) judge(a reply) (string, error) {
	if a.broken != "" && a.truncated {
		if len(a.problems) == 0 {
			return r.goOn(a)
		}
		return r.sendBack(a, nil)
	}
	r.progress(Progress{Stage: StageChecking})
	files, err := edited(r.req.Files, r.base, r.editor.Project())
	if err != nil {
		return "", err
	}
	after := r.check(files)
	errs, warnings := r.before.fresh(after)
	if a.broken == "" && len(a.problems) == 0 && len(errs) == 0 {
		return "", r.finish(a.answer.summary, warnings)
	}
	return r.sendBack(a, errs)
}

// sendBack writes the message that sends an answer back, if there is an
// attempt left.
func (r *run) sendBack(a reply, errs plxerr.Diagnostics) (string, error) {
	r.result.Errors = errs
	if err := r.attempt(a); err != nil {
		return "", err
	}
	r.result.Repairs++
	r.progress(Progress{Stage: StageRepairing, Attempt: r.result.Repairs, Findings: len(a.problems) + len(errs)})
	return r.repair(a, errs)
}

// attempt counts one more try, or says why there is none left.
func (r *run) attempt(a reply) error {
	r.attempts++
	if int64(r.attempts) <= r.lim.Get(limits.AiRepairAttempts) {
		return nil
	}
	if i := slices.IndexFunc(a.problems, func(p ops.Problem) bool { return p.Forbidden }); i >= 0 {
		return plxerr.New(plxerr.AIOperationNotAllowed, "the model insisted on a change that only a person may make: %s", a.problems[i].Message)
	}
	return plxerr.New(plxerr.AIOutputInvalid, "the answer still had %d errors after %d repair attempts", max(1, len(a.problems)+len(r.result.Errors)), r.result.Repairs)
}

// goOn asks for the rest of an answer that was cut off.
func (r *run) goOn(a reply) (string, error) {
	if err := r.attempt(a); err != nil {
		return "", err
	}
	text, err := r.runner.prompts.Continue(a.applied)
	if err != nil {
		return "", fmt.Errorf("loop: %w", err)
	}
	return text, nil
}

// finish turns the edited project into the changes a person reviews.
func (r *run) finish(summary string, warnings plxerr.Diagnostics) error {
	changes := ops.Diff(r.base, r.editor.Project())
	if c, found := ops.Forbidden(changes); found {
		return plxerr.New(plxerr.AIOperationNotAllowed, "the result changes %s of %s, which only a person may do", c.Path, c.File)
	}
	r.result.Changes, r.result.Summary, r.result.Warnings, r.result.Errors = changes, shorten(summary), warnings, nil
	return nil
}

// summaryLength bounds the model's account of its work, in characters.
const summaryLength = 1_000

// shorten cuts a text that is too long for a summary.
func shorten(s string) string {
	s = strings.TrimSpace(s)
	if runes := []rune(s); len(runes) > summaryLength {
		return string(runes[:summaryLength]) + "…"
	}
	return s
}
