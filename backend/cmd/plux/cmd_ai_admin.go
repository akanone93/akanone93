// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"flag"
	"fmt"
	"io"
	"slices"
	"strconv"
	"strings"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

const (
	aiProviderUsage = "Usage: plux ai provider list|add|set|remove [flags]\n\n" +
		"Manages the services that run models. It needs the permission ai.manage, and with --installation\n" +
		"an installation administrator (docs/guides/ai-setup.md).\n"
	aiModelUsage          = "Usage: plux ai model add|set|test|use|remove [flags]\n\nManages the models of the providers and which model does which task.\n"
	aiProviderListUsage   = "Usage: plux ai provider list [--installation] [--json]\n\nLists the providers with their models, and which model does which task."
	aiProviderAddUsage    = "Usage: plux ai provider add <key> --url url [--name text] [--credential-stdin] [--installation [--offer all|ids]] [--json]\n\nAdds a service that speaks the OpenAI-compatible chat completions API."
	aiProviderSetUsage    = "Usage: plux ai provider set <key> [--url url] [--name text] [--credential-stdin | --clear-credential] [--enable | --disable] [--installation [--offer all|none|ids]] [--json]\n\nChanges a provider. What you do not name stays. Another host needs its credential again."
	aiProviderRemoveUsage = "Usage: plux ai provider remove <key> [--installation] [--json]\n\nRemoves a provider with its models."
	aiModelAddUsage       = "Usage: plux ai model add <provider> <model> [--name text] [--context tokens] [--installation] [--detach] [--json]\n\n" +
		"Adds a model by the name its provider uses, and waits for its test. The first model does every task\n" +
		"until you choose another with plux ai model use."
	aiModelSetUsage    = "Usage: plux ai model set <model> [--name text] [--context tokens] [--installation] [--json]\n\nChanges a model's name or the size of its context window."
	aiModelTestUsage   = "Usage: plux ai model test <model> [--installation] [--detach] [--json]\n\nAsks a model a few small questions to learn what it can do."
	aiModelRemoveUsage = "Usage: plux ai model remove <model> [--installation] [--json]\n\nRemoves a model."
	aiModelUseUsage    = "Usage: plux ai model use <model>|none [--task page|edit|graph|mock|plugin] [--fallback model] [--installation] [--json]\n\n" +
		"Says which model does a task, and which one takes over while its provider is not available. Without\n" +
		"--task it is the model of every task without a choice of its own; none removes the choice."
	aiPolicyUsage = "Usage: plux ai policy [off|local|any] [--json]\n\n" +
		"Shows which providers the organisation allows, or sets it: none, those inside the installation, or any."
)

// installationFlag is the flag of the commands that work on the
// installation's providers instead of the organisation's.
func installationFlag(set *flag.FlagSet, v *bool) {
	set.BoolVar(v, "installation", false, "work on the installation's providers, as an installation administrator")
}

// providers reads what a scope sees.
func (r aiRun) providers(ctx context.Context, installation bool) (*pluxv1.ListAiProvidersResponse, error) {
	res, err := r.admin.ListAiProviders(ctx, connect.NewRequest(&pluxv1.ListAiProvidersRequest{InstallationWide: installation}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	return res.Msg, nil
}

// provider finds a provider the scope administers by its key or id.
func (r aiRun) provider(ctx context.Context, ref string, installation bool) (*pluxv1.AiProvider, error) {
	all, err := r.providers(ctx, installation)
	if err != nil {
		return nil, err
	}
	foreign := false
	for _, p := range all.GetProviders() {
		switch {
		case p.GetKey() != ref && p.GetId() != ref:
		case p.GetInstallation() == installation:
			return p, nil
		default:
			foreign = true
		}
	}
	if foreign {
		return nil, usageError(strconv.Quote(ref) + " is a provider of the installation; an installation administrator changes it with --installation")
	}
	return nil, usageError("there is no provider " + strconv.Quote(ref) + "; see plux ai provider list")
}

// model finds a model by its id, its name, the provider's name for it, or
// provider/model. With own, only models of the scope's own providers count.
func (r aiRun) model(ctx context.Context, ref string, installation, own bool) (*pluxv1.AiModel, error) {
	all, err := r.providers(ctx, installation)
	if err != nil {
		return nil, err
	}
	var found []*pluxv1.AiModel
	var names []string
	for _, p := range all.GetProviders() {
		if own && p.GetInstallation() != installation {
			continue
		}
		for _, m := range p.GetModels() {
			if full := p.GetKey() + "/" + m.GetModel(); slices.Contains([]string{m.GetId(), m.GetName(), m.GetModel(), full}, ref) {
				found, names = append(found, m), append(names, full)
			}
		}
	}
	switch len(found) {
	case 1:
		return found[0], nil
	case 0:
		return nil, usageError("there is no model " + strconv.Quote(ref) + "; see plux ai provider list")
	default:
		return nil, usageError(strconv.Quote(ref) + " names several models: " + strings.Join(names, ", "))
	}
}

// aiProviderList lists the providers.
func aiProviderList() aiCommand {
	var installation bool
	return aiCommand{
		usage: aiProviderListUsage, flags: func(set *flag.FlagSet) { installationFlag(set, &installation) },
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			all, err := r.providers(ctx, installation)
			if err != nil {
				return aiResult{}, err
			}
			return providersResult(all), nil
		},
	}
}

// providerFlags are the flags that describe a provider.
type providerFlags struct {
	url, name, offer                                string
	fromStdin, clear, enable, disable, installation bool
}

// apply changes a specification as the flags say.
func (f providerFlags) apply(r aiRun, spec *pluxv1.AiProviderSpec) error {
	spec.BaseUrl, spec.Name = firstOf(f.url, spec.GetBaseUrl()), firstOf(f.name, spec.GetName())
	switch {
	case f.fromStdin && f.clear:
		return usageError("give --credential-stdin or --clear-credential, not both")
	case f.enable && f.disable:
		return usageError("give --enable or --disable, not both")
	case f.offer != "" && !f.installation:
		return usageError("only a provider of the installation is offered to organisations; --offer goes with --installation")
	}
	spec.ClearCredential, spec.Enabled = f.clear, (spec.GetEnabled() || f.enable) && !f.disable
	switch f.offer {
	case "":
	case "all":
		spec.OfferedToAll, spec.OfferedTo = true, nil
	case "none":
		spec.OfferedToAll, spec.OfferedTo = false, nil
	default:
		spec.OfferedToAll, spec.OfferedTo = false, splitList(f.offer)
	}
	if !f.fromStdin {
		return nil
	}
	raw, err := io.ReadAll(io.LimitReader(r.e.stdin, 1<<16))
	if err != nil {
		return fmt.Errorf("read the credential: %w", err)
	}
	if spec.Credential = strings.TrimSpace(string(raw)); spec.GetCredential() == "" {
		return usageError("--credential-stdin: standard input is empty")
	}
	return nil
}

// register adds the flags of both add and set.
func (f *providerFlags) register(set *flag.FlagSet) {
	set.StringVar(&f.url, "url", "", "the API's base `address`, such as https://api.example.com/v1")
	set.StringVar(&f.name, "name", "", "the `name` people see (default the key)")
	set.BoolVar(&f.fromStdin, "credential-stdin", false, "read the credential from standard input; it is stored sealed and never shown")
	set.StringVar(&f.offer, "offer", "", "the organisations that may use it: all, none or their `ids`, comma-separated")
	installationFlag(set, &f.installation)
}

// aiProviderAdd adds a provider.
func aiProviderAdd() aiCommand {
	var f providerFlags
	return aiCommand{usage: aiProviderAddUsage, positional: 1, flags: f.register, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		if f.url == "" {
			return aiResult{}, usageError("name the provider's address with --url")
		}
		spec := &pluxv1.AiProviderSpec{Name: r.args[0], Enabled: true}
		if err := f.apply(r, spec); err != nil {
			return aiResult{}, err
		}
		res, err := r.admin.CreateAiProvider(ctx, connect.NewRequest(&pluxv1.CreateAiProviderRequest{Key: r.args[0], Spec: spec, InstallationWide: f.installation}))
		if err != nil {
			return aiResult{}, err //nolint:wrapcheck // reported as is
		}
		p := res.Msg.GetProvider()
		text := providerLine(p) + "Add a model with:\n  plux ai model add " + p.GetKey() + " <model>" + installationArg(f.installation) + "\n"
		if f.installation && !spec.GetOfferedToAll() && len(spec.GetOfferedTo()) == 0 {
			text += "No organisation may use it yet; offer it with:\n  plux ai provider set " + p.GetKey() + " --installation --offer all\n"
		}
		return aiResult{view: providerView(p), text: text}, nil
	}}
}

// installationArg repeats --installation in a suggested command.
func installationArg(installation bool) string {
	if installation {
		return " --installation"
	}
	return ""
}

// aiProviderSet changes a provider.
func aiProviderSet() aiCommand {
	var f providerFlags
	return aiCommand{
		usage: aiProviderSetUsage, positional: 1,
		flags: func(set *flag.FlagSet) {
			f.register(set)
			set.BoolVar(&f.clear, "clear-credential", false, "remove the stored credential")
			set.BoolVar(&f.enable, "enable", false, "use the provider again")
			set.BoolVar(&f.disable, "disable", false, "keep the provider, but ask none of its models")
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			p, err := r.provider(ctx, r.args[0], f.installation)
			if err != nil {
				return aiResult{}, err
			}
			// The call replaces the whole specification: it starts from what is stored.
			spec := &pluxv1.AiProviderSpec{
				Name: p.GetName(), BaseUrl: p.GetBaseUrl(), Enabled: p.GetEnabled(), OfferedToAll: p.GetOfferedToAll(), OfferedTo: p.GetOfferedTo(),
			}
			if err := f.apply(r, spec); err != nil {
				return aiResult{}, err
			}
			res, err := r.admin.UpdateAiProvider(ctx, connect.NewRequest(&pluxv1.UpdateAiProviderRequest{Id: p.GetId(), Spec: spec, InstallationWide: f.installation}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return aiResult{view: providerView(res.Msg.GetProvider()), text: providerText(res.Msg.GetProvider())}, nil
		},
	}
}

// aiProviderRemove removes a provider.
func aiProviderRemove() aiCommand {
	var installation bool
	return aiCommand{
		usage: aiProviderRemoveUsage, positional: 1, flags: func(set *flag.FlagSet) { installationFlag(set, &installation) },
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			p, err := r.provider(ctx, r.args[0], installation)
			if err != nil {
				return aiResult{}, err
			}
			if _, err := r.admin.DeleteAiProvider(ctx, connect.NewRequest(&pluxv1.DeleteAiProviderRequest{Id: p.GetId(), InstallationWide: installation})); err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return aiResult{view: map[string]any{"removed": p.GetId()}, text: fmt.Sprintf("Removed %s and its %d %s.\n", p.GetKey(), len(p.GetModels()), plural(len(p.GetModels()), "model"))}, nil
		},
	}
}

// contextFlag is the flag for the size of a model's context window.
func contextFlag(set *flag.FlagSet, v *int) {
	set.IntVar(v, "context", 0, "the size of the context window in `tokens`; leave it out if you do not know it")
}

// aiModelAdd adds a model and waits for its test.
func aiModelAdd() aiCommand {
	var modelName string
	var window int
	var installation, detach bool
	return aiCommand{
		usage: aiModelAddUsage, positional: 2,
		flags: func(set *flag.FlagSet) {
			set.StringVar(&modelName, "name", "", "the `name` people see (default the model)")
			contextFlag(set, &window)
			installationFlag(set, &installation)
			set.BoolVar(&detach, "detach", false, "do not wait for the test")
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			tokens, err := contextTokens(window)
			if err != nil {
				return aiResult{}, err
			}
			p, err := r.provider(ctx, r.args[0], installation)
			if err != nil {
				return aiResult{}, err
			}
			res, err := r.admin.CreateAiModel(ctx, connect.NewRequest(&pluxv1.CreateAiModelRequest{
				ProviderId: p.GetId(), Model: r.args[1], Name: modelName, ContextTokens: tokens, InstallationWide: installation,
			}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return r.tested(ctx, res.Msg.GetModel(), installation, detach)
		},
	}
}

// contextTokens checks the value of --context.
func contextTokens(n int) (int32, error) {
	if n < 0 || n > 1<<30 {
		return 0, usageError("--context is a number of tokens, such as 32768")
	}
	return int32(n), nil
}

// aiModelSet changes a model.
func aiModelSet() aiCommand {
	var modelName string
	var window int
	var installation bool
	return aiCommand{
		usage: aiModelSetUsage, positional: 1,
		flags: func(set *flag.FlagSet) {
			set.StringVar(&modelName, "name", "", "the `name` people see")
			contextFlag(set, &window)
			installationFlag(set, &installation)
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			tokens, err := contextTokens(window)
			if err != nil {
				return aiResult{}, err
			}
			m, err := r.model(ctx, r.args[0], installation, true)
			if err != nil {
				return aiResult{}, err
			}
			if tokens == 0 {
				tokens = m.GetContextTokens()
			}
			res, err := r.admin.UpdateAiModel(ctx, connect.NewRequest(&pluxv1.UpdateAiModelRequest{
				Id: m.GetId(), Name: firstOf(modelName, m.GetName()), ContextTokens: tokens, InstallationWide: installation,
			}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return aiResult{view: modelView(res.Msg.GetModel()), text: modelLine(res.Msg.GetModel()) + "\n"}, nil
		},
	}
}

// aiModelTest tests a model again.
func aiModelTest() aiCommand {
	var installation, detach bool
	return aiCommand{
		usage: aiModelTestUsage, positional: 1,
		flags: func(set *flag.FlagSet) {
			installationFlag(set, &installation)
			set.BoolVar(&detach, "detach", false, "do not wait for the result")
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			m, err := r.model(ctx, r.args[0], installation, true)
			if err != nil {
				return aiResult{}, err
			}
			res, err := r.admin.TestAiModel(ctx, connect.NewRequest(&pluxv1.TestAiModelRequest{Id: m.GetId(), InstallationWide: installation}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return r.tested(ctx, res.Msg.GetModel(), installation, detach)
		},
	}
}

// testTimeout is how long a command waits for the test of a model: longer
// than a local model needs to load.
const testTimeout = 5 * time.Minute

// tested waits for the test of a model, unless detach, and shows what the
// model can do.
func (r aiRun) tested(ctx context.Context, m *pluxv1.AiModel, installation, detach bool) (aiResult, error) {
	if !detach {
		_, _ = fmt.Fprintln(r.notice, "Asking the model a few small questions")
	}
	waiting, stop := context.WithTimeout(ctx, testTimeout)
	defer stop()
	for wait := r.e.pollInterval; !detach && untested(m); wait = min(2*wait, 8*r.e.pollInterval) {
		if sleep(waiting, wait) != nil {
			return aiResult{}, fmt.Errorf("the test of %s has not finished; it goes on while a process with the ai role runs. See it with plux ai provider list", plain(m.GetName()))
		}
		var err error
		if m, err = r.model(ctx, m.GetId(), installation, true); err != nil {
			return aiResult{}, err
		}
	}
	return aiResult{view: modelView(m), text: modelLine(m) + "\n", failed: m.GetTest() == pluxv1.AiModelTest_AI_MODEL_TEST_FAILED}, nil
}

// untested reports whether the test of a model has not finished.
func untested(m *pluxv1.AiModel) bool {
	return m.GetTest() == pluxv1.AiModelTest_AI_MODEL_TEST_TESTING || m.GetTest() == pluxv1.AiModelTest_AI_MODEL_TEST_UNTESTED
}

// aiModelRemove removes a model.
func aiModelRemove() aiCommand {
	var installation bool
	return aiCommand{
		usage: aiModelRemoveUsage, positional: 1, flags: func(set *flag.FlagSet) { installationFlag(set, &installation) },
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			m, err := r.model(ctx, r.args[0], installation, true)
			if err != nil {
				return aiResult{}, err
			}
			if _, err := r.admin.DeleteAiModel(ctx, connect.NewRequest(&pluxv1.DeleteAiModelRequest{Id: m.GetId(), InstallationWide: installation})); err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return aiResult{view: map[string]any{"removed": m.GetId()}, text: "Removed " + plain(m.GetName()) + ".\n"}, nil
		},
	}
}

// aiTasks are the values of --task.
var aiTasks = map[string]pluxv1.AiTask{
	"": pluxv1.AiTask_AI_TASK_UNSPECIFIED, "page": pluxv1.AiTask_AI_TASK_PAGE, "edit": pluxv1.AiTask_AI_TASK_EDIT,
	"graph": pluxv1.AiTask_AI_TASK_GRAPH, "mock": pluxv1.AiTask_AI_TASK_MOCK, "plugin": pluxv1.AiTask_AI_TASK_PLUGIN,
}

// aiModelUse chooses the model of a task.
func aiModelUse() aiCommand {
	var task, fallback string
	var installation bool
	return aiCommand{
		usage: aiModelUseUsage, positional: 1,
		flags: func(set *flag.FlagSet) {
			set.StringVar(&task, "task", "", "the `task`: page, edit, graph, mock or plugin (default every task without a choice of its own)")
			set.StringVar(&fallback, "fallback", "", "the `model` that takes over")
			installationFlag(set, &installation)
		},
		run: func(ctx context.Context, r aiRun) (aiResult, error) {
			t, ok := aiTasks[task]
			if !ok {
				return aiResult{}, usageError("--task is page, edit, graph, mock or plugin")
			}
			req := &pluxv1.SetAiTaskModelRequest{Task: t, InstallationWide: installation}
			for _, choice := range []struct {
				ref  string
				into *string
			}{{r.args[0], &req.ModelId}, {fallback, &req.FallbackModelId}} {
				if choice.ref == "" || choice.ref == "none" {
					continue
				}
				m, err := r.model(ctx, choice.ref, installation, false)
				if err != nil {
					return aiResult{}, err
				}
				*choice.into = m.GetId()
			}
			if _, err := r.admin.SetAiTaskModel(ctx, connect.NewRequest(req)); err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			all, err := r.providers(ctx, installation)
			if err != nil {
				return aiResult{}, err
			}
			return aiResult{view: map[string]any{"tasks": choiceViews(all)}, text: choicesText(all)}, nil
		},
	}
}

// aiPolicies are the values of plux ai policy.
var aiPolicies = map[string]pluxv1.AiProviders{
	"off": pluxv1.AiProviders_AI_PROVIDERS_OFF, "local": pluxv1.AiProviders_AI_PROVIDERS_LOCAL, "any": pluxv1.AiProviders_AI_PROVIDERS_ANY,
}

// policyText explains a policy.
func policyText(p pluxv1.AiProviders) string {
	switch p { //nolint:exhaustive // off is what is left
	case pluxv1.AiProviders_AI_PROVIDERS_ANY:
		return "any: every provider the organisation has may be used.\n"
	case pluxv1.AiProviders_AI_PROVIDERS_LOCAL:
		return "local: only models inside the installation may be used.\n"
	default:
		return "off: nobody in the organisation can use AI.\n"
	}
}

// aiPolicy shows or sets the organisation's policy.
func aiPolicy() aiCommand {
	return aiCommand{usage: aiPolicyUsage, positional: -1, run: func(ctx context.Context, r aiRun) (aiResult, error) {
		switch len(r.args) {
		case 0:
			res, err := r.admin.GetAiPolicy(ctx, connect.NewRequest(&pluxv1.GetAiPolicyRequest{}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			text := policyText(res.Msg.GetProviders())
			if !res.Msg.GetEnabled() {
				text += "The installation does not permit AI (ai.enabled), so nothing is used either way.\n"
			}
			return aiResult{view: map[string]any{"policy": enumName(res.Msg.GetProviders().String(), "AI_PROVIDERS_"), "enabled": res.Msg.GetEnabled()}, text: text}, nil
		case 1:
			policy, ok := aiPolicies[r.args[0]]
			if !ok {
				return aiResult{}, usageError("the policy is off, local or any")
			}
			res, err := r.admin.SetAiPolicy(ctx, connect.NewRequest(&pluxv1.SetAiPolicyRequest{Providers: policy}))
			if err != nil {
				return aiResult{}, err //nolint:wrapcheck // reported as is
			}
			return aiResult{view: map[string]any{"policy": enumName(res.Msg.GetProviders().String(), "AI_PROVIDERS_")}, text: policyText(res.Msg.GetProviders())}, nil
		default:
			return aiResult{}, usageError("name one policy: off, local or any")
		}
	}}
}

// providersResult shows the providers and the choices.
func providersResult(all *pluxv1.ListAiProvidersResponse) aiResult {
	views := make([]map[string]any, 0, len(all.GetProviders()))
	var b strings.Builder
	for _, p := range all.GetProviders() {
		views = append(views, providerView(p))
		b.WriteString(providerText(p))
	}
	if len(views) == 0 {
		b.WriteString("No providers. Add one with plux ai provider add.\n")
	}
	b.WriteString(choicesText(all))
	return aiResult{view: map[string]any{"providers": views, "tasks": choiceViews(all)}, text: b.String()}
}

// providerLine is a provider in one line.
func providerLine(p *pluxv1.AiProvider) string {
	notes := []string{plain(p.GetName()), p.GetBaseUrl()}
	if p.GetInstallation() {
		notes = append(notes, "of the installation")
	}
	if p.GetLocal() {
		notes = append(notes, "local")
	}
	if p.GetCredentialHint() != "" {
		notes = append(notes, "credential "+plain(p.GetCredentialHint()))
	}
	if !p.GetEnabled() {
		notes = append(notes, "switched off")
	}
	return p.GetKey() + ": " + strings.Join(notes, ", ") + "\n"
}

// providerText is a provider with its models.
func providerText(p *pluxv1.AiProvider) string {
	var b strings.Builder
	b.WriteString(providerLine(p))
	for _, m := range p.GetModels() {
		b.WriteString("  " + modelLine(m) + "\n")
	}
	return b.String()
}

// modelLine says what a model can do.
func modelLine(m *pluxv1.AiModel) string {
	s := plain(m.GetModel())
	if m.GetName() != m.GetModel() {
		s += " (" + plain(m.GetName()) + ")"
	}
	switch m.GetTest() {
	case pluxv1.AiModelTest_AI_MODEL_TEST_PASSED:
		s += ": passed, format " + m.GetFormat()
		if m.GetImages() {
			s += ", reads images"
		}
		if !m.GetReportsUsage() {
			s += ", tokens are estimated"
		}
	case pluxv1.AiModelTest_AI_MODEL_TEST_FAILED:
		s += ": failed, " + m.GetTestCode() + " " + plain(m.GetTestMessage())
	case pluxv1.AiModelTest_AI_MODEL_TEST_TESTING:
		s += ": the test is running"
	case pluxv1.AiModelTest_AI_MODEL_TEST_UNTESTED, pluxv1.AiModelTest_AI_MODEL_TEST_UNSPECIFIED:
		s += ": not tested"
	}
	if m.GetContextTokens() > 0 {
		s += fmt.Sprintf(", %d tokens of context", m.GetContextTokens())
	}
	return s
}

// choicesText says which model does which task.
func choicesText(all *pluxv1.ListAiProvidersResponse) string {
	var rows [][]string
	names := modelNames(all)
	for _, t := range all.GetTasks() {
		model, whose := names[t.GetModelId()], ""
		if t.GetFallbackModelId() != "" {
			model += ", then " + names[t.GetFallbackModelId()]
		}
		if t.GetInstallation() {
			whose = "the installation's choice"
		}
		rows = append(rows, []string{"  " + taskName(t.GetTask()), model, whose})
	}
	if len(rows) == 0 {
		return "No model is chosen for any task.\n"
	}
	return "Models by task:\n" + table(rows)
}

// modelNames maps the models of a list to provider/model.
func modelNames(all *pluxv1.ListAiProvidersResponse) map[string]string {
	names := map[string]string{}
	for _, p := range all.GetProviders() {
		for _, m := range p.GetModels() {
			names[m.GetId()] = p.GetKey() + "/" + m.GetModel()
		}
	}
	return names
}

func choiceViews(all *pluxv1.ListAiProvidersResponse) []map[string]any {
	names := modelNames(all)
	out := make([]map[string]any, 0, len(all.GetTasks()))
	for _, t := range all.GetTasks() {
		task := taskName(t.GetTask())
		if t.GetTask() == pluxv1.AiTask_AI_TASK_UNSPECIFIED {
			task = "default"
		}
		out = append(out, map[string]any{
			"task": task, "modelId": t.GetModelId(), "model": names[t.GetModelId()], "fallbackModelId": t.GetFallbackModelId(),
			"fallbackModel": names[t.GetFallbackModelId()], "installation": t.GetInstallation(),
		})
	}
	return out
}

func providerView(p *pluxv1.AiProvider) map[string]any {
	models := make([]map[string]any, 0, len(p.GetModels()))
	for _, m := range p.GetModels() {
		models = append(models, modelView(m))
	}
	return map[string]any{
		"id": p.GetId(), "key": p.GetKey(), "name": p.GetName(), "baseUrl": p.GetBaseUrl(), "credentialHint": p.GetCredentialHint(), "enabled": p.GetEnabled(),
		"installation": p.GetInstallation(), "local": p.GetLocal(), "offeredToAll": p.GetOfferedToAll(), "offeredTo": nonNil(p.GetOfferedTo()), "models": models,
	}
}

func modelView(m *pluxv1.AiModel) map[string]any {
	return map[string]any{
		"id": m.GetId(), "model": m.GetModel(), "name": m.GetName(), "contextTokens": m.GetContextTokens(), "test": enumName(m.GetTest().String(), "AI_MODEL_TEST_"),
		"testCode": m.GetTestCode(), "testMessage": m.GetTestMessage(), "testedAt": timeView(m.GetTestedAt()), "format": m.GetFormat(), "images": m.GetImages(), "reportsUsage": m.GetReportsUsage(),
	}
}
