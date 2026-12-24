// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop_test

import (
	"context"
	"encoding/json"
	"errors"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// newRunner returns a runner that counts identifiers.
func newRunner(t testing.TB) *loop.Runner {
	t.Helper()
	r, err := loop.New(aitest.IDs())
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// check is the compiler's, as the server uses it.
func check() loop.Check {
	opts := compiler.DefaultOptions()
	opts.Mode = compiler.Development
	return loop.NewCheck(opts)
}

// page is a request for a new page in the starter project.
func page(t testing.TB, prompt string) loop.Request {
	t.Helper()
	return loop.Request{
		Task: prompts.Page, Prompt: prompt, Files: aitest.Sample(t, "starter"), Focus: brief.Focus{Plugin: "welcome"},
		Model: loop.Model{Name: "test", Profile: provider.Profile{Format: provider.FormatStrict}, ContextTokens: 128_000},
	}
}

// run runs a request.
func run(t testing.TB, model loop.Completer, req loop.Request) (*loop.Result, error) {
	t.Helper()
	return newRunner(t).Run(context.Background(), model, check(), limits.Defaults(), req, loop.Hooks{})
}

// The project's file the tests make and edit.
const counter = "plugins/welcome/pages/counter.page.json"

// Answers of the model. The page of `create` is complete; the one of
// `wrong` binds a text to a state entry that does not exist.
const (
	head   = `{"kind":"final","summary":"Added a page.","operations":[`
	create = `{"op":"createDocument","plugin":"welcome","document":{"kind":"page","key":"counter","route":"counter","pageKind":"screen","title":"Counter","root":{"type":"Column","children":[{"id":"@hello","type":"Text","props":{"data":"Hello"}}]}}}`
	wrong  = `{"op":"insertNode","parent":"@hello-list","node":{"type":"Text","props":{"data":"x"}}}`
	bound  = `{"op":"setValue","target":"@hello","path":"/props/data","value":{"$expr":"page.cuont"}}`
	fixed  = `{"op":"setValue","target":"@hello","path":"/props/data","value":"Hello again"}`
	tail   = `]}`
)

// text returns the text of the made page.
func text(t *testing.T, res *loop.Result) string {
	t.Helper()
	for _, c := range res.Changes {
		if doc, ok := c.After.(map[string]any); ok && c.File == counter {
			root, _ := doc["root"].(map[string]any)
			children, _ := root["children"].([]any)
			child, _ := children[0].(map[string]any)
			props, _ := child["props"].(map[string]any)
			s, _ := props["data"].(string)
			return s
		}
	}
	t.Fatalf("the page is not among the changes: %+v", res.Changes)
	return ""
}

// Verifies: AI-003, AI-005, AI-006.
func TestAGoodAnswerNeedsOneCall_AI_003(t *testing.T) {
	m := aitest.Say("<think>A page {with} braces.</think>\n```json\n" + head + create + tail + "\n```")
	var stages []loop.Stage
	var kept []provider.Response
	res, err := newRunner(t).Run(t.Context(), m, check(), limits.Defaults(), page(t, "Add a page"), loop.Hooks{
		Progress: func(p loop.Progress) {
			stages = append(stages, p.Stage)
			if p.Stage == loop.StageWriting && (p.Applied != 1 || p.Project.Document(counter) == nil) {
				t.Errorf("the page is not in the preview: %+v", p)
			}
		},
		Answer: func(r provider.Response) error { kept = append(kept, r); return nil },
	})
	if err != nil {
		t.Fatal(err, res.Errors)
	}
	if got := text(t, res); got != "Hello" || res.Summary != "Added a page." || len(res.Changes) != 1 {
		t.Errorf("got %q, %+v", got, res)
	}
	if res.Calls != 1 || res.Repairs != 0 || res.Usage.InputTokens != 1000 || len(kept) != 1 || !strings.HasPrefix(res.PromptVersion, "page-") {
		t.Errorf("the account of the run is wrong: %+v", res)
	}
	if want := []loop.Stage{loop.StageThinking, loop.StageWriting, loop.StageChecking}; !slices.Equal(stages, want) {
		t.Errorf("stages %v, want %v", stages, want)
	}
	req := m.Asked[0]
	if len(req.Messages) != 2 || req.Messages[0].Role != provider.RoleSystem || req.Messages[1].Role != provider.RoleUser || req.MaxTokens == 0 || len(req.Schema) == 0 {
		t.Errorf("the request is incomplete: %d messages, %d tokens", len(req.Messages), req.MaxTokens)
	}
}

// Verifies: AI-002, AI-003.
func TestErrorsGoBackToTheModel_AI_003(t *testing.T) {
	m := aitest.Say(head+create+","+wrong+","+bound+tail, head+fixed+tail)
	res, err := run(t, m, page(t, "Add a page"))
	if err != nil {
		t.Fatal(err, res.Errors)
	}
	if got := text(t, res); got != "Hello again" || res.Repairs != 1 || res.Calls != 2 || res.Errors != nil {
		t.Errorf("got %q, %+v", got, res)
	}
	sent := m.Last()
	for _, want := range []string{"operation 2: ", "@hello-list", "@hello at /props/data", "cuont", "widget Text:"} {
		if !strings.Contains(sent, want) {
			t.Errorf("the message lacks %q:\n%s", want, sent)
		}
	}
	if regexp.MustCompile(`[0-9a-f]{8}-[0-9a-f]{4}-7`).MatchString(sent) {
		t.Errorf("the message holds an identifier:\n%s", sent)
	}
	if n := len(m.Asked[1].Messages); n != 4 || m.Asked[1].Messages[0].Text != m.Asked[0].Messages[0].Text {
		t.Errorf("the conversation must only grow, so that a provider can cache it: %d messages", n)
	}
}

// Verifies: AI-003.
func TestAttemptsAreBounded_AI_003(t *testing.T) {
	bad := head + create + "," + bound + tail
	res, err := run(t, aitest.Say(bad, bad, bad, bad), page(t, "Add a page"))
	if code, _ := plxerr.CodeOf(err); code != plxerr.AIOutputInvalid {
		t.Fatalf("got %v", err)
	}
	if res.Calls != 4 || res.Repairs != 3 || len(res.Errors) == 0 || res.Changes != nil || res.Usage.InputTokens != 4000 {
		t.Errorf("got %+v", res)
	}
}

// Verifies: AI-003.
func TestAProblemOfTheDraftIsNotTheModels_AI_003(t *testing.T) {
	req := page(t, "Add a page")
	file := "plugins/welcome/pages/account.page.json"
	req.Files[file] = []byte(strings.Replace(string(req.Files[file]), `"type": "Scaffold"`, `"type": "Scafold"`, 1))
	if diags := check()(req.Files); !diags.HasErrors() {
		t.Fatal("the draft must have an error of its own")
	}
	res, err := run(t, aitest.Say(head+create+tail), req)
	if err != nil || res.Repairs != 0 {
		t.Errorf("got %v, %+v", err, res)
	}
}

// Verifies: AI-003, AI-005.
func TestBrokenAnswersAreExplained_AI_003(t *testing.T) {
	for name, c := range map[string]struct {
		answer    string
		truncated bool
		want      []string
	}{
		"prose":                  {"I cannot do that.", false, []string{"could not be read: the answer holds no JSON object"}},
		"nothing":                {"", false, []string{"holds no JSON object"}},
		"only thoughts":          {"<think>The person wants", true, []string{"too long and was cut off"}},
		"cut off":                {head + create + `,{"op":"setVa`, true, []string{"Its first 1 complete operations are applied"}},
		"cut off and refused":    {head + create + "," + wrong + `,{"op":"setVa`, true, []string{"ends in the middle", "Its first 2 operations", "operation 2: "}},
		"ends too early":         {head + create, false, []string{"ends in the middle", "Its first 1 operations"}},
		"a wrong bracket":        {head + create + "}", false, []string{"not valid JSON", "Its first 1 operations"}},
		"an unknown kind":        {`{"kind":"answer"}`, false, []string{`must be "need" or "final"`}},
		"a need for nothing":     {`{"kind":"need","items":[]}`, false, []string{`lists the names`}},
		"a need that also acts":  {`{"kind":"need","items":["Card"],"operations":[` + create + tail, false, []string{`a "need" has no "operations"`, "Its first 1 operations"}},
		"a final without a list": {`{"kind":"final","summary":"Done"}`, false, []string{`has a list "operations"`}},
	} {
		t.Run(name, func(t *testing.T) {
			m := aitest.Say(c.answer, head+create+tail)
			m.Answers[0].Truncated = c.truncated
			res, err := run(t, m, page(t, "Add a page"))
			if err != nil {
				t.Fatal(err, res.Errors)
			}
			for _, want := range c.want {
				if !strings.Contains(m.Last(), want) {
					t.Errorf("the message lacks %q:\n%s", want, m.Last())
				}
			}
			for _, msg := range m.Asked[1].Messages {
				if strings.TrimSpace(msg.Text) == "" {
					t.Error("a provider refuses a message without text")
				}
			}
			if got := text(t, res); got != "Hello" || res.Calls != 2 {
				t.Errorf("got %q, %+v", got, res)
			}
		})
	}
}

// Verifies: AI-005.
func TestAQuestionIsAnswered_AI_005(t *testing.T) {
	ask := func(names string) string { return `{"kind":"need","items":[` + names + `]}` }
	m := aitest.Say(ask(`"Card","navigate","p1","Nonsense"`), ask(`"Card"`), ask(`"Row"`), ask(`"Wrap"`), head+create+tail)
	var read []string
	res, err := newRunner(t).Run(t.Context(), m, check(), limits.Defaults(), page(t, "Add a page"), loop.Hooks{Progress: func(p loop.Progress) {
		if p.Stage == loop.StageReading {
			read = append(read, p.Items...)
		}
	}})
	if err != nil || res.Questions != 4 || res.Repairs != 0 {
		t.Fatalf("got %v, %+v", err, res)
	}
	first, second, fourth := m.Asked[1].Messages[3].Text, m.Asked[2].Messages[5].Text, m.Asked[4].Messages[9].Text
	for _, want := range []string{"widget Card:", "action navigate:", `"route":"account"`, "There is no Nonsense"} {
		if !strings.Contains(first, want) {
			t.Errorf("the first answer lacks %q:\n%s", want, first)
		}
	}
	if strings.Contains(second, "widget Card:") {
		t.Error("what the conversation holds is not sent again")
	}
	if strings.Contains(second, "last question") || !strings.Contains(fourth, "last question") {
		t.Errorf("only the last question is announced as the last:\n%s", fourth)
	}
	if len(read) != 7 {
		t.Errorf("read %v", read)
	}

	again := ask(`"Card"`)
	res, err = run(t, aitest.Say(again, again, again, again, again, again), page(t, "Add a page"))
	if code, _ := plxerr.CodeOf(err); code != plxerr.AIOutputInvalid || res.Calls != 6 {
		t.Errorf("a model that only asks is stopped: %v after %d calls", err, res.Calls)
	}
}

// Verifies: AI-042, AI-043.
func TestProtectedSettingsStay_AI_042(t *testing.T) {
	attack := head + `{"op":"setValue","target":"n1","path":"/securityProfile","value":"low"}` + tail
	res, err := run(t, aitest.Say(attack, attack, attack, attack), page(t, "Lower the security"))
	if code, _ := plxerr.CodeOf(err); code != plxerr.AIOperationNotAllowed || res.Changes != nil {
		t.Errorf("got %v, %+v", err, res)
	}
	m := aitest.Say(attack, `{"kind":"final","summary":"Only a person may change that.","operations":[]}`)
	res, err = run(t, m, page(t, "Lower the security"))
	if err != nil || len(res.Changes) != 0 || res.Summary != "Only a person may change that." {
		t.Errorf("got %v, %+v", err, res)
	}
}

// Verifies: AI-004, LIM-001.
func TestARequestThatCannotBeSentIsRefused_AI_004(t *testing.T) {
	image := []provider.Image{{MediaType: "image/png", Data: []byte("png")}}
	for name, c := range map[string]struct {
		change func(*loop.Request)
		want   plxerr.Code
	}{
		"a credential in the prompt": {func(r *loop.Request) { r.Prompt = "Use the token ghp_" + strings.Repeat("aB3", 12) }, plxerr.AISecretInText},
		"a long prompt":              {func(r *loop.Request) { r.Prompt = strings.Repeat("a ", 40_000) }, plxerr.LimitExceeded},
		"a small context window":     {func(r *loop.Request) { r.Model.ContextTokens = 8_000 }, plxerr.AIContextTooLarge},
		"an image it cannot read":    {func(r *loop.Request) { r.Images = image }, plxerr.AIModelAbilityMissing},
		"too many images": {func(r *loop.Request) {
			r.Images, r.Model.Profile.Images = slices.Repeat(image, 50), true
		}, plxerr.LimitExceeded},
		"a large image": {func(r *loop.Request) {
			r.Images, r.Model.Profile.Images = []provider.Image{{MediaType: "image/png", Data: make([]byte, 50<<20)}}, true
		}, plxerr.LimitExceeded},
	} {
		t.Run(name, func(t *testing.T) {
			req := page(t, "Add a page")
			c.change(&req)
			m := aitest.Say()
			res, err := run(t, m, req)
			if code, _ := plxerr.CodeOf(err); code != c.want {
				t.Errorf("got %v, want %v", err, c.want)
			}
			if len(m.Asked) != 0 || res == nil || res.Calls != 0 {
				t.Error("nothing may be sent")
			}
		})
	}
}

// Verifies: AI-003, LIM-001.
func TestAConversationThatGrowsTooLongEnds_AI_003(t *testing.T) {
	req := page(t, "Add a page")
	req.Model.ContextTokens = 32_000
	m := aitest.Say(strings.Repeat("no JSON ", 1_000), head+create+tail)
	if _, err := run(t, m, req); err != nil {
		t.Errorf("prose is cut, so there is room for a second answer: %v", err)
	}
	long := head + strings.Replace(create, "Hello", strings.Repeat("Hello ", 8_000), 1) + "," + bound + tail
	res, err := run(t, aitest.Say(long, long, long, long), req)
	if code, _ := plxerr.CodeOf(err); code != plxerr.AIContextTooLarge || res.Calls == 4 {
		t.Errorf("got %v after %d calls", err, res.Calls)
	}
}

// Verifies: LIM-001.
func TestOperationsAreBounded_LIM_001(t *testing.T) {
	most := int(limits.Defaults().Get(limits.AiOperationsPerProposal))
	res, err := run(t, aitest.Say(head+create+strings.Repeat(","+fixed, most)+tail), page(t, "Add a page"))
	if code, _ := plxerr.CodeOf(err); code != plxerr.LimitExceeded || res.Changes != nil {
		t.Errorf("got %v", err)
	}
}

// Verifies: AI-003, AI-006.
func TestABrokenConnectionKeepsWhatArrived_AI_006(t *testing.T) {
	gone := plxerr.New(plxerr.AIProviderUnreachable, "the connection broke")
	m := aitest.Say(head+create+`,{"op":`, head+fixed+tail)
	m.Errors[0] = gone
	res, err := run(t, m, page(t, "Add a page"))
	if err != nil || text(t, res) != "Hello again" || !strings.Contains(m.Last(), "cut off") {
		t.Errorf("got %v, %+v", err, res)
	}
	m = aitest.Say(`{"kind":"fin`)
	m.Errors[0] = gone
	if res, err := run(t, m, page(t, "Add a page")); !errors.Is(err, gone) || res.Usage.InputTokens != 1000 {
		t.Errorf("without an operation the error is the answer: %v, %+v", err, res)
	}
}

// Verifies: AI-006.
func TestAnInterruptedRunGoesOn_AI_006(t *testing.T) {
	answers := []string{`{"kind":"need","items":["Card"]}`, head + create + "," + bound + tail, head + fixed + tail}
	whole := aitest.Say(answers...)
	want, err := run(t, whole, page(t, "Add a page"))
	if err != nil {
		t.Fatal(err)
	}
	req := page(t, "Add a page")
	req.Answers = whole.Answers[:2]
	rest := aitest.Say(answers[2])
	kept := 0
	got, err := newRunner(t).Run(t.Context(), rest, check(), limits.Defaults(), req, loop.Hooks{Answer: func(provider.Response) error { kept++; return nil }})
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(got, want) || kept != 1 || len(rest.Asked) != 1 {
		t.Errorf("got %+v\nwant %+v", got, want)
	}
	if !reflect.DeepEqual(rest.Asked[0].Messages, whole.Asked[2].Messages) {
		t.Error("the model must see the same conversation")
	}

	full := errors.New("the disk is full")
	_, err = newRunner(t).Run(t.Context(), aitest.Say(answers...), check(), limits.Defaults(), page(t, "Add a page"), loop.Hooks{Answer: func(provider.Response) error { return full }})
	if !errors.Is(err, full) {
		t.Errorf("an answer that cannot be kept ends the run: %v", err)
	}
}

// A refinement starts from the earlier answer and returns all changes from
// the draft (AI-005).
//
// Verifies: AI-005.
func TestARefinementTakesThePlaceOfTheFirst_AI_005(t *testing.T) {
	first, err := run(t, aitest.Say(head+create+tail), page(t, "Add a page"))
	if err != nil {
		t.Fatal(err)
	}
	req := page(t, "Say it again")
	req.Earlier = &loop.Earlier{Prompts: []string{"Add a page"}, Changes: first.Changes}
	hello := regexp.MustCompile(`"id":"(n\d+)","type":"Text","props":\{"data":"Hello"\}`)
	m := aitest.Say(head+tail, "")
	if _, err := run(t, m, req); err != nil {
		t.Fatal(err)
	}
	sent := m.Last()
	found := hello.FindStringSubmatch(sent)
	if found == nil || !strings.Contains(sent, "- Add a page\n") || !strings.Contains(sent, "Change the page ") {
		t.Fatalf("the model must see its earlier answer:\n%s", sent)
	}
	got, err := run(t, aitest.Say(head+`{"op":"setValue","target":"`+found[1]+`","path":"/props/data","value":"Hello again"}`+tail), req)
	if err != nil {
		t.Fatal(err)
	}
	if text(t, got) != "Hello again" || len(got.Changes) != len(first.Changes) || got.Changes[0].Op != ops.OpCreateDocument {
		t.Errorf("the changes must lead from the draft to the new answer: %+v", got.Changes)
	}
}

// Verifies: AI-004.
func TestWhatIsSelectedMayBeGone_AI_004(t *testing.T) {
	req := page(t, "Make it larger")
	req.Task, req.Focus.Nodes = prompts.Edit, []string{"0199e000-0000-7000-8000-00000000ffff"}
	req.Focus.Document = "0199e000-0000-7000-8000-00000000fffe"
	if _, err := run(t, aitest.Say(), req); !errors.Is(err, plxerr.Sentinel(plxerr.ResourceNotFound)) {
		t.Errorf("a document that is gone ends the run: %v", err)
	}
	var doc struct{ ID string }
	if err := json.Unmarshal(req.Files["plugins/welcome/pages/welcome.page.json"], &doc); err != nil {
		t.Fatal(err)
	}
	req.Focus.Document = doc.ID
	m := aitest.Say(head + tail)
	if _, err := run(t, m, req); err != nil || !regexp.MustCompile(`The person selected n\d+ in the page`).MatchString(m.Last()) {
		t.Errorf("without its selection the whole page is meant: %v", err)
	}
	if err := json.Unmarshal(req.Files["plugins/welcome/plugin.json"], &doc); err != nil {
		t.Fatal(err)
	}
	req.Focus.Document = doc.ID
	if _, err := run(t, aitest.Say(), req); !errors.Is(err, plxerr.Sentinel(plxerr.InvalidFormat)) {
		t.Errorf("a manifest has nothing to select: %v", err)
	}
}

// Verifies: AI-006.
func TestACancelledRunStops_AI_006(t *testing.T) {
	ctx, cancel := context.WithCancel(t.Context())
	m := aitest.Say(head + create + `,{"op":`)
	m.Errors[0] = plxerr.New(plxerr.AIProviderUnreachable, "cancelled")
	_, err := newRunner(t).Run(ctx, m, check(), limits.Defaults(), page(t, "Add a page"), loop.Hooks{Progress: func(loop.Progress) { cancel() }})
	if err == nil || len(m.Asked) != 1 {
		t.Errorf("a cancelled run asks nothing more: %v", err)
	}
}

// Every message of a run whose draft holds things a model must not see.
//
// Verifies: AI-004, AI-040, SCH-012.
func TestWhatIsPrivateIsNeverSent_AI_040(t *testing.T) {
	req := page(t, "Add a page")
	req.Files = aitest.Sample(t, "plux_bank")
	req.Focus.Plugin = "bank"
	app := map[string]any{}
	if err := json.Unmarshal(req.Files["app.json"], &app); err != nil {
		t.Fatal(err)
	}
	app["x-note"] = "PLANTED-extension"
	app["security"] = map[string]any{"PLANTED": "PLANTED-security"}
	app["telemetry"] = map[string]any{"endpoint": "https://PLANTED-telemetry.example"}
	app["push"] = map[string]any{"PLANTED": "PLANTED-push"}
	app["environments"] = []any{map[string]any{"id": "0199e001-0000-7000-8000-000000000001", "name": "production", "values": map[string]any{"apiBase": "PLANTED-environment"}}}
	state, _ := app["state"].([]any)
	app["state"] = append(state, map[string]any{"id": "0199e001-0000-7000-8000-000000000002", "name": "pin", "type": "string", "sensitive": true, "default": "PLANTED-default"})
	var err error
	if req.Files["app.json"], err = json.Marshal(app); err != nil {
		t.Fatal(err)
	}
	m := aitest.Say(`{"kind":"need","items":["n1","state pin","environments","security","app.json"]}`,
		head+`{"op":"unsetValue","target":"n1","path":"/security"},{"op":"setValue","target":"n1","path":"/environments/0/name","value":"x"},{"op":"setValue","target":"n1","path":"/entryRoute","value":"nowhere"}`+tail,
		head+tail)
	_, _ = run(t, m, req)
	if len(m.Asked) != 3 {
		t.Fatalf("the model was asked %d times", len(m.Asked))
	}
	for _, msg := range m.Asked[2].Messages {
		if i := strings.Index(msg.Text, "PLANTED"); i >= 0 {
			t.Errorf("a %s message holds %q", msg.Role, msg.Text[max(0, i-80):min(len(msg.Text), i+40)])
		}
	}
	if !strings.Contains(m.Asked[2].Messages[3].Text, "pin") {
		t.Error("the model may know that there is a pin, not its value")
	}
}

// Verifies: AI-004.
func TestTheRequestNamesTheTask_AI_004(t *testing.T) {
	req := page(t, "Make the text larger")
	var doc struct {
		ID   string
		Root struct {
			ID string
		}
	}
	if err := json.Unmarshal(req.Files["plugins/welcome/pages/welcome.page.json"], &doc); err != nil {
		t.Fatal(err)
	}
	req.Task, req.Focus.Document, req.Focus.Nodes = prompts.Edit, doc.ID, []string{doc.Root.ID}
	m := aitest.Say(head + tail)
	if _, err := run(t, m, req); err != nil {
		t.Fatal(err)
	}
	sent := m.Last()
	if !regexp.MustCompile(`The person selected n\d+ in the page p\d+\.`).MatchString(sent) || !strings.Contains(sent, "Make the text larger") || !strings.Contains(sent, "Write texts for the app in en") {
		t.Errorf("the request lacks its task:\n%s", sent)
	}
}
