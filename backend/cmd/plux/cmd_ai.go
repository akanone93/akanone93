// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"io"
	"slices"
	"strconv"
	"strings"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

const (
	aiUsageText = "Usage: plux ai <command> [flags]\n\n" +
		"Asks a model for a change of an app and shows what it proposes. Nothing reaches the draft\n" +
		"until you accept it (AI-005).\n\n" +
		"Commands:\n" +
		"  page      ask for a new page, or for a change of one, and wait for the proposal\n" +
		"  plugin    ask for the pages of a plugin and the way from one to the next\n" +
		"  graph     ask for a new action graph, or for a change of one\n" +
		"  mock      ask for example data for the data sources of a document\n" +
		"  refine    ask for a change of a proposal\n" +
		"  list      your proposals of an app, newest first\n" +
		"  show      a proposal with its changes\n" +
		"  accept    write changes of a proposal to the draft\n" +
		"  reject    close a proposal without writing anything\n" +
		"  cancel    stop a request that is still running\n" +
		"  status    what you can use here, and what is left of your limits\n" +
		"  usage     what was used, by person, task and model\n" +
		"  provider  list | add | set | remove the services that run models\n" +
		"  model     add | set | test | use | remove the models of a provider\n" +
		"  policy    show or set which providers the organisation allows\n"
	aiPageUsage = "Usage: plux ai page [--plugin key | --document path] [--detach] [--app id] [--json] <prompt>\n\n" +
		"Asks for a new page in a plugin, or with --document for a change of that page.\n" + aiAskNote
	aiPluginUsage = "Usage: plux ai plugin [--plugin key] [--detach] [--app id] [--json] <prompt>\n\n" +
		"Asks for the pages of a plugin that exists and the way from one to the next.\n" + aiAskNote
	aiGraphUsage = "Usage: plux ai graph [--plugin key | --document path] [--detach] [--app id] [--json] <prompt>\n\n" +
		"Asks for a new action graph in a plugin, or with --document for a change of that graph.\n" + aiAskNote
	aiMockUsage = "Usage: plux ai mock --document path [--detach] [--app id] [--json] <prompt>\n\n" +
		"Asks for example data for the data sources of a page, a component, a plugin or the app. The\n" +
		"prompt can name the data sources or say what the data is like.\n" + aiAskNote
	aiAskNote = "Waits for the proposal. A document is named by its path in the project, such as\n" +
		"plugins/shop/pages/home.page.json. A prompt of - is read from standard input. Interrupting the\n" +
		"command does not stop the request: see plux ai show and plux ai cancel."
	aiRefineUsage = "Usage: plux ai refine <proposal> [--detach] [--json] <prompt>\n\n" +
		"Asks for a change of a proposal, such as \"make the header smaller\". The new proposal replaces it."
	aiListUsage   = "Usage: plux ai list [--app id] [--json]\n\nLists your proposals of an app, newest first."
	aiShowUsage   = "Usage: plux ai show <proposal> [--json]\n\nShows a proposal with its changes. With --json, also the values before and after."
	aiAcceptUsage = "Usage: plux ai accept <proposal> [--changes numbers | --skip-security] [--json]\n\n" +
		"Writes the changes to the draft, as one step that can be undone. Changes that need each other are\n" +
		"accepted together. A change that touches security is accepted by its number only (AI-042)."
	aiRejectUsage = "Usage: plux ai reject <proposal> [--json]\n\nCloses a proposal without writing anything."
	aiCancelUsage = "Usage: plux ai cancel <proposal> [--json]\n\nStops a request that has not finished."
	aiStatusUsage = "Usage: plux ai status [--app id] [--json]\n\nShows what you can use in an app, why not the rest, and what is left of your limits."
	aiSpentUsage  = "Usage: plux ai usage [--from day] [--to day] [--json]\n\n" +
		"Shows what was used, by person, task and model. Without the permission ai.manage you see your own use."
)

// aiListed is the number of proposals plux ai list prints.
const aiListed = 50

// aiCommand is one command of plux ai.
type aiCommand struct {
	usage string
	// positional is the number of arguments; negative leaves it to run.
	positional int
	// app says that the command is about one app.
	app   bool
	flags func(*flag.FlagSet)
	run   func(context.Context, aiRun) (aiResult, error)
}

// aiRun is what a command works with.
type aiRun struct {
	e      env
	c      common
	cl     *clients
	ai     pluxv1connect.AiServiceClient
	admin  pluxv1connect.AiProviderServiceClient
	args   []string
	notice io.Writer
}

// aiResult is what a command prints; failed makes it exit with 1.
type aiResult struct {
	view   any
	text   string
	failed bool
}

// aiCommands are the commands of plux ai; those of a group are named with
// its name first.
var aiCommands = map[string]func() aiCommand{
	"page": aiPage, "plugin": aiPlugin, "graph": aiGraph, "mock": aiMock, "refine": aiRefine, "list": aiList, "show": aiShow, "accept": aiAccept, "reject": aiReject,
	"cancel": aiCancel, "status": aiStatus, "usage": aiSpent, "policy": aiPolicy,
	"provider list": aiProviderList, "provider add": aiProviderAdd, "provider set": aiProviderSet, "provider remove": aiProviderRemove,
	"model add": aiModelAdd, "model set": aiModelSet, "model test": aiModelTest, "model use": aiModelUse, "model remove": aiModelRemove,
}

// ai runs plux ai (CLI-003).
func (e env) ai(args []string) int {
	usage := aiUsageText
	if len(args) > 0 && (args[0] == "provider" || args[0] == "model") {
		if usage = aiProviderUsage; args[0] == "model" {
			usage = aiModelUsage
		}
		if len(args) > 1 && isHelp(args[1]) {
			_, _ = fmt.Fprint(e.stdout, usage)
			return exitOK
		}
		args = append([]string{strings.Join(args[:min(2, len(args))], " ")}, args[min(2, len(args)):]...)
	}
	if len(args) > 0 {
		if command, ok := aiCommands[args[0]]; ok {
			return e.runAI("ai "+args[0], args[1:], command())
		}
	}
	_, _ = fmt.Fprint(e.stderr, usage)
	return exitUsage
}

// runAI parses the flags of a command, runs it and prints its result.
func (e env) runAI(cmd string, args []string, command aiCommand) int {
	c := common{dir: "."}
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	c.register(set, false)
	if command.app {
		set.StringVar(&c.app, "app", "", "the app `id` (default plux.json)")
	}
	if command.flags != nil {
		command.flags(set)
	}
	rest, code, ok := parseInterleaved(set, args, e.stderr, command.usage)
	if !ok {
		return code
	}
	if command.positional >= 0 && len(rest) != command.positional {
		set.Usage()
		return exitUsage
	}
	if err := c.resolve(); err != nil {
		return e.fail(cmd, err)
	}
	if command.app {
		if err := needApp(c); err != nil {
			return e.fail(cmd, err)
		}
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail(cmd, err)
	}
	opts := connect.WithInterceptors(e.headers(c.server, cl.token, c.org))
	ctx, stop := e.context()
	defer stop()
	res, err := command.run(ctx, aiRun{
		e: e, c: c, cl: cl, args: rest, notice: e.stderr,
		ai:    pluxv1connect.NewAiServiceClient(e.httpClient, c.server, opts),
		admin: pluxv1connect.NewAiProviderServiceClient(e.httpClient, c.server, opts),
	})
	if err != nil {
		return e.fail(cmd, err)
	}
	if code := e.emit(c.json, res.view, res.text); code != exitOK || !res.failed {
		return code
	}
	return exitFailed
}

// prompt returns the prompt an argument gives; - reads standard input.
func (r aiRun) prompt(arg string) (string, error) {
	if arg != "-" {
		return arg, nil
	}
	raw, err := io.ReadAll(io.LimitReader(r.e.stdin, 1<<20))
	if err != nil {
		return "", fmt.Errorf("read the prompt: %w", err)
	}
	return strings.TrimSpace(string(raw)), nil
}

// detachFlag is the flag of the commands that wait for a proposal.
func detachFlag(set *flag.FlagSet, detach *bool) {
	set.BoolVar(detach, "detach", false, "print the proposal's id and do not wait")
}

// aiAsk is a command that asks a model for something new, or for a change
// of a document.
type aiAsk struct {
	usage string
	task  pluxv1.AiTask
	// creates says that the task can make something in a plugin, document
	// that it can be about a document.
	creates, document bool
}

// aiPage asks for a page.
func aiPage() aiCommand {
	return aiAsk{usage: aiPageUsage, task: pluxv1.AiTask_AI_TASK_PAGE, creates: true, document: true}.command()
}

// aiPlugin asks for the pages of a plugin.
func aiPlugin() aiCommand {
	return aiAsk{usage: aiPluginUsage, task: pluxv1.AiTask_AI_TASK_PLUGIN, creates: true}.command()
}

// aiGraph asks for an action graph.
func aiGraph() aiCommand {
	return aiAsk{usage: aiGraphUsage, task: pluxv1.AiTask_AI_TASK_GRAPH, creates: true, document: true}.command()
}

// aiMock asks for example data.
func aiMock() aiCommand {
	return aiAsk{usage: aiMockUsage, task: pluxv1.AiTask_AI_TASK_MOCK, document: true}.command()
}

// command returns the command.
func (a aiAsk) command() aiCommand {
	var plugin, document string
	var detach bool
	return aiCommand{
		usage: a.usage, positional: 1, app: true,
		flags: func(set *flag.FlagSet) {
			if a.creates {
				set.StringVar(&plugin, "plugin", "", "the `key` of the plugin (default the app's only plugin)")
			}
			if a.document {
				set.StringVar(&document, "document", "", "the `path` of the document the request is about")
			}
			detachFlag(set, &detach)
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			prompt, err := r.prompt(r.args[0])
			if err != nil {
				return aiResult{}, err
			}
			req := &pluxv1.StartProposalRequest{AppId: r.c.app, Task: a.task, Prompt: prompt, Document: document}
			if req.PluginId, err = r.place(ctx, a, plugin, document); err != nil {
				return aiResult{}, err
			}
			res, err := r.ai.StartProposal(ctx, connect.NewRequest(req))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return r.follow(ctx, res.Msg.GetProposal(), detach)
		},
	}
}

// aiRefine asks for a change of a proposal.
func aiRefine() aiCommand {
	var detach bool
	return aiCommand{
		usage: aiRefineUsage, positional: 2, flags: func(set *flag.FlagSet) { detachFlag(set, &detach) },
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			prompt, err := r.prompt(r.args[1])
			if err != nil {
				return aiResult{}, err
			}
			res, err := r.ai.RefineProposal(ctx, connect.NewRequest(&pluxv1.RefineProposalRequest{Id: r.args[0], Prompt: prompt}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return r.follow(ctx, res.Msg.GetProposal(), detach)
		},
	}
}

// place returns the plugin a request is about: the one of its document, or
// the one that gets something new. It is empty for a document of the app.
func (r aiRun) place(ctx context.Context, a aiAsk, plugin, document string) (string, error) {
	if document == "" {
		if !a.creates {
			return "", usageError("name the document with --document, such as plugins/shop/pages/home.page.json")
		}
		return r.pluginID(ctx, plugin)
	}
	if plugin != "" {
		return "", usageError("--plugin is for something new; --document says which plugin it is in")
	}
	place, ok := schema.PlaceOf(document)
	if !ok {
		return "", usageError(strconv.Quote(document) + " is no document of a project; a page is plugins/<plugin>/pages/<key>.page.json")
	}
	if place.Plugin == "" {
		return "", nil
	}
	return r.pluginID(ctx, place.Plugin)
}

// pluginID finds a plugin by its key; without one, the app's only plugin.
func (r aiRun) pluginID(ctx context.Context, key string) (string, error) {
	res, err := r.cl.plugin.ListPlugins(ctx, connect.NewRequest(&pluxv1.ListPluginsRequest{AppId: r.c.app, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return "", err //nolint:wrapcheck // reported as is
	}
	plugins := slices.DeleteFunc(res.Msg.GetPlugins(), func(p *pluxv1.Plugin) bool { return p.GetArchived() })
	if key == "" && len(plugins) == 1 {
		return plugins[0].GetId(), nil
	}
	for _, p := range plugins {
		if key != "" && (p.GetKey() == key || p.GetId() == key) {
			return p.GetId(), nil
		}
	}
	keys := strings.Join(keysOf(plugins), ", ")
	switch {
	case len(plugins) == 0:
		return "", usageError("the app has no plugin; what you ask for belongs to one")
	case key == "":
		return "", usageError("name the plugin with --plugin: " + keys)
	}
	return "", usageError("the app has no plugin " + strconv.Quote(key) + "; it has " + keys)
}

// follow waits for a request that was started, unless detach, and returns
// what came of it.
func (r aiRun) follow(ctx context.Context, p *pluxv1.AiProposal, detach bool) (aiResult, error) {
	if detach {
		return aiResult{view: proposalView(p), text: fmt.Sprintf("Request %s is queued. See it with:\n  plux ai show %s\n", p.GetId(), p.GetId())}, nil
	}
	done, err := r.watch(ctx, p.GetId())
	if err != nil {
		return aiResult{}, err
	}
	return aiResult{view: proposalView(done), text: proposalText(done), failed: done.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_READY}, nil
}

// watchRetries is how often in a row a lost connection is taken up again.
const watchRetries = 10

// watch follows a request to its end. The request does not depend on it: a
// lost connection is taken up again, and an interrupt leaves it running.
func (r aiRun) watch(ctx context.Context, id string) (*pluxv1.AiProposal, error) {
	var last string
	say := func(line string) {
		if line != "" && line != last {
			_, _ = fmt.Fprintln(r.notice, line)
		}
		last = line
	}
	for failures := 0; ; {
		p, heard, err := r.watchOnce(ctx, id, say)
		if p != nil {
			return p, nil
		}
		if ctx.Err() != nil {
			return nil, fmt.Errorf("stopped waiting; the request goes on. See it with plux ai show %s, or stop it with plux ai cancel %s", id, id)
		}
		if err != nil && answered(err) {
			return nil, err
		}
		if heard {
			failures = 0
		}
		if failures++; failures > watchRetries {
			return nil, fmt.Errorf("the connection is lost, but the request goes on. See it with plux ai show %s: %w", id, errors.Join(err, errNoEnd))
		}
		if sleep(ctx, time.Duration(failures)*r.e.pollInterval) != nil {
			continue // the next round reports the interrupt
		}
	}
}

// errNoEnd is the reason when a stream ends early without an error.
var errNoEnd = errors.New("the server ended the stream before the request was finished")

// watchOnce follows a request over one connection. heard is true when
// anything arrived.
func (r aiRun) watchOnce(ctx context.Context, id string, say func(string)) (p *pluxv1.AiProposal, heard bool, err error) {
	stream, err := r.ai.WatchProposal(ctx, connect.NewRequest(&pluxv1.WatchProposalRequest{Id: id}))
	if err != nil {
		return nil, false, err //nolint:wrapcheck // reported as is
	}
	defer func() { _ = stream.Close() }()
	for stream.Receive() {
		heard = true
		if p := stream.Msg().GetProposal(); p != nil {
			return p, true, nil
		}
		say(progressText(stream.Msg()))
	}
	return nil, heard, stream.Err() //nolint:wrapcheck // reported as is
}

// answered reports whether an error is the server's answer to the call, not
// a connection that failed: asking again gives the same.
func answered(err error) bool {
	switch connect.CodeOf(err) { //nolint:exhaustive // every other code is worth another try
	case connect.CodeNotFound, connect.CodePermissionDenied, connect.CodeUnauthenticated, connect.CodeInvalidArgument,
		connect.CodeFailedPrecondition, connect.CodeUnimplemented:
		return true
	default:
		return false
	}
}

// aiList lists the caller's proposals of an app.
func aiList() aiCommand {
	return aiCommand{usage: aiListUsage, app: true, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		res, err := r.ai.ListProposals(ctx, connect.NewRequest(&pluxv1.ListProposalsRequest{AppId: r.c.app, Page: &pluxv1.Page{PageSize: aiListed}}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		views := make([]map[string]any, 0, len(res.Msg.GetProposals()))
		var rows [][]string
		for _, p := range res.Msg.GetProposals() {
			views = append(views, proposalView(p))
			rows = append(rows, []string{p.GetId(), statusName(p.GetStatus()), taskName(p.GetTask()), p.GetCreatedAt().AsTime().Format(time.DateTime), firstWords(p.GetPrompt())})
		}
		text := table(rows)
		if len(rows) == 0 {
			text = "No proposals. Ask for a page with plux ai page.\n"
		}
		return aiResult{view: map[string]any{"proposals": views}, text: text}, nil
	}}
}

// aiShow shows a proposal.
func aiShow() aiCommand {
	return aiCommand{usage: aiShowUsage, positional: 1, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		res, err := r.ai.GetProposal(ctx, connect.NewRequest(&pluxv1.GetProposalRequest{Id: r.args[0]}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		return aiResult{view: proposalView(res.Msg.GetProposal()), text: proposalText(res.Msg.GetProposal())}, nil
	}}
}

// aiReject closes a proposal.
func aiReject() aiCommand {
	return aiCommand{usage: aiRejectUsage, positional: 1, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		res, err := r.ai.RejectProposal(ctx, connect.NewRequest(&pluxv1.RejectProposalRequest{Id: r.args[0]}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		return aiResult{view: proposalView(res.Msg.GetProposal()), text: "Rejected. The draft is as it was.\n"}, nil
	}}
}

// aiCancel stops a request.
func aiCancel() aiCommand {
	return aiCommand{usage: aiCancelUsage, positional: 1, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		res, err := r.ai.CancelProposal(ctx, connect.NewRequest(&pluxv1.CancelProposalRequest{Id: r.args[0]}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		return aiResult{view: proposalView(res.Msg.GetProposal()), text: "Cancelled.\n"}, nil
	}}
}

// aiAccept writes changes of a proposal to the draft.
func aiAccept() aiCommand {
	var numbers string
	var skip bool
	return aiCommand{
		usage: aiAcceptUsage, positional: 1,
		flags: func(set *flag.FlagSet) {
			set.StringVar(&numbers, "changes", "", "the `numbers` of the changes to accept, comma-separated (default all)")
			set.BoolVar(&skip, "skip-security", false, "accept every change but those that touch security")
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			changes, err := changeNumbers(numbers)
			switch {
			case err != nil:
				return aiResult{}, err
			case len(changes) > 0 && skip:
				return aiResult{}, usageError("give --changes or --skip-security, not both")
			}
			got, err := r.ai.GetProposal(ctx, connect.NewRequest(&pluxv1.GetProposalRequest{Id: r.args[0]}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			p := got.Msg.GetProposal()
			// A proposal is decided once: what is left out now cannot be
			// accepted later, so it is never left out silently.
			if left := securityChanges(p); len(left) > 0 && len(changes) == 0 && !skip {
				return aiResult{}, usageError("some changes touch security and need your decision:\n" + changesText(left) +
					"Name every change you accept with --changes, or accept the others with --skip-security")
			}
			drafts := draftsOf(p)
			defer r.releaseLocks(ctx, p.GetAppId(), drafts)
			for _, id := range drafts {
				if _, err := r.cl.plugin.AcquireLock(ctx, connect.NewRequest(&pluxv1.AcquireLockRequest{AppId: p.GetAppId(), PluginId: id, Session: importSession})); err != nil {
					return aiResult{}, err //nolint:wrapcheck // reported as is
				}
			}
			res, err := r.ai.ApplyProposal(ctx, connect.NewRequest(&pluxv1.ApplyProposalRequest{Id: p.GetId(), Changes: changes, SessionId: importSession}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return acceptedResult(res.Msg), nil
		},
	}
}

// draftsOf lists the drafts a proposal changes, by plugin id: its plugin's,
// and the app's own, whose id is empty.
func draftsOf(p *pluxv1.AiProposal) []string {
	var out []string
	for _, c := range p.GetChanges() {
		id := ""
		if strings.HasPrefix(c.GetFile(), "plugins/") {
			id = p.GetPluginId()
		}
		if !slices.Contains(out, id) {
			out = append(out, id)
		}
	}
	return out
}

// releaseLocks gives up the editing locks that accepting took, so that
// nobody waits for them to expire (SRV-040). It is best effort.
func (r aiRun) releaseLocks(ctx context.Context, app string, drafts []string) {
	for _, id := range drafts {
		_, _ = r.cl.plugin.ReleaseLock(ctx, connect.NewRequest(&pluxv1.ReleaseLockRequest{AppId: app, PluginId: id, Session: importSession}))
	}
}

// changeNumbers reads the value of --changes.
func changeNumbers(v string) ([]int32, error) {
	var out []int32
	for _, s := range splitList(v) {
		n, err := strconv.ParseInt(s, 10, 32)
		if err != nil || n < 1 {
			return nil, usageError(strconv.Quote(s) + " is not the number of a change")
		}
		out = append(out, int32(n)) //nolint:gosec // parsed as 32 bits
	}
	return out, nil
}

// securityChanges are the changes that are accepted by name only.
func securityChanges(p *pluxv1.AiProposal) []*pluxv1.AiChange {
	var out []*pluxv1.AiChange
	for _, c := range p.GetChanges() {
		if len(c.GetSecurity()) > 0 {
			out = append(out, c)
		}
	}
	return out
}

// aiStatus shows what the caller can use.
func aiStatus() aiCommand {
	return aiCommand{usage: aiStatusUsage, app: true, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		res, err := r.ai.GetAiAvailability(ctx, connect.NewRequest(&pluxv1.GetAiAvailabilityRequest{AppId: r.c.app}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		tasks := make([]map[string]any, 0, len(res.Msg.GetTasks()))
		var rows [][]string
		for _, t := range res.Msg.GetTasks() {
			tasks = append(tasks, map[string]any{
				"task": taskName(t.GetTask()), "available": t.GetAvailable(), "code": t.GetCode(), "reason": t.GetReason(),
				"provider": t.GetProvider(), "model": t.GetModel(), "local": t.GetLocal(), "images": t.GetImages(),
			})
			state := "no: " + t.GetCode() + " " + t.GetReason()
			if t.GetAvailable() {
				state = "yes, " + by(t.GetModel(), t.GetProvider(), t.GetLocal())
			}
			rows = append(rows, []string{taskName(t.GetTask()), state})
		}
		return aiResult{
			view: map[string]any{"tasks": tasks, "limits": limitViews(res.Msg.GetLimits())},
			text: table(rows) + limitsText(res.Msg.GetLimits()),
		}, nil
	}}
}

// aiSpent shows what was used.
func aiSpent() aiCommand {
	var from, to string
	return aiCommand{
		usage: aiSpentUsage,
		flags: func(set *flag.FlagSet) {
			set.StringVar(&from, "from", "", "the first `day`, as YYYY-MM-DD in UTC (default the first of the month)")
			set.StringVar(&to, "to", "", "the last `day` (default today)")
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			res, err := r.ai.GetAiUsage(ctx, connect.NewRequest(&pluxv1.GetAiUsageRequest{From: from, To: to}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			views := make([]map[string]any, 0, len(res.Msg.GetRows()))
			rows := [][]string{{"PERSON", "TASK", "MODEL", "REQUESTS", "TOKENS IN", "TOKENS OUT"}}
			line := func(who, task, model string, u *pluxv1.AiUsage) []string {
				return []string{who, task, model, strconv.FormatInt(u.GetRequests(), 10), strconv.FormatInt(u.GetInputTokens(), 10), strconv.FormatInt(u.GetOutputTokens(), 10)}
			}
			for _, u := range res.Msg.GetRows() {
				view := usageView(u.GetUsage())
				view["person"], view["task"], view["provider"], view["model"] = u.GetActor().GetDisplay(), taskName(u.GetTask()), u.GetProvider(), u.GetModel()
				views = append(views, view)
				rows = append(rows, line(u.GetActor().GetDisplay(), taskName(u.GetTask()), u.GetModel(), u.GetUsage()))
			}
			rows = append(rows, line("Total", "", "", res.Msg.GetTotal()))
			return aiResult{
				view: map[string]any{"rows": views, "total": usageView(res.Msg.GetTotal()), "limits": limitViews(res.Msg.GetLimits())},
				text: table(rows) + limitsText(res.Msg.GetLimits()),
			}, nil
		},
	}
}
