// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop_test

import (
	"context"
	"encoding/json"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// reader is a model whose prepared answers name what it read: {{home}}
// stands for the first group of the expression home in what it was sent.
type reader struct {
	*aitest.Model
	t     *testing.T
	names map[string]string
}

// Complete fills the names in and gives the next answer.
func (m reader) Complete(ctx context.Context, req provider.Request, onText func(string)) (provider.Response, error) {
	var sent strings.Builder
	for _, msg := range req.Messages[1:] {
		sent.WriteString(msg.Text + "\n")
	}
	if n := len(m.Asked); n < len(m.Answers) {
		for name, expr := range m.names {
			if !strings.Contains(m.Answers[n].Text, "{{"+name+"}}") {
				continue
			}
			found := regexp.MustCompile(expr).FindStringSubmatch(sent.String())
			if found == nil {
				m.t.Fatalf("the model was not told of %s (%s):\n%s", name, expr, sent.String())
			}
			m.Answers[n].Text = strings.ReplaceAll(m.Answers[n].Text, "{{"+name+"}}", found[1])
		}
	}
	return m.Model.Complete(ctx, req, onText)
}

// replay is a request with the answers of a model: what it asks for first,
// the operations that do what was asked, one that is wrong, and the one that
// repairs it.
type replay struct {
	sample string
	files  map[string]string
	focus  brief.Focus
	// document is the file the request is about; its identifier is read.
	document, prompt, need string
	names                  map[string]string
	good                   []string
	wrong, finding, repair string
	// changes are the operations and files a person reviews.
	changes []string
}

// The manifest and the blank screen of a plugin that was just created.
const (
	shopManifest = `{"schemaVersion":"1.0.0","kind":"plugin","id":"01e0c450-6c00-7000-8000-00000000f001","key":"shop","name":"Shop","team":"starter",` +
		`"entryPage":"01e0c450-6c00-7000-8000-00000000f002","pages":["01e0c450-6c00-7000-8000-00000000f002"],"icon":{"monogram":{"text":"S","background":"#5B3DF5"}}}`
	shopHome = `{"schemaVersion":"1.0.0","kind":"page","id":"01e0c450-6c00-7000-8000-00000000f002","key":"home","route":"shop","pageKind":"screen",` +
		`"title":"Shop","root":{"id":"01e0c450-6c00-7000-8000-00000000f003","type":"Scaffold"}}`
)

// replays has one request for each task.
var replays = map[prompts.Task]replay{
	prompts.Page: {
		sample: "starter", focus: brief.Focus{Plugin: "welcome"}, prompt: "Add a counter", need: `"Column"`,
		good:  []string{create},
		wrong: bound, finding: "cuont", repair: fixed,
		changes: []string{"createDocument " + counter},
	},
	prompts.Edit: {
		sample: "starter", document: "plugins/welcome/pages/places.page.json",
		focus:  brief.Focus{Plugin: "welcome", Nodes: []string{"01e0c450-6c00-7000-8000-000000000068"}},
		prompt: "Put a note above the map", need: `"Column"`,
		names: map[string]string{"body": `The person selected (n\d+) in`, "map": `"id":"(n\d+)","type":"MapCard"`},
		good: []string{
			`{"op":"setValue","target":"{{body}}","path":"/props/padding","value":{"all":8}}`,
			`{"op":"replaceNode","target":"{{map}}","node":{"type":"Column","children":[{"id":"@note","type":"Text","props":{"data":"Tap a place"}},{"id":"{{map}}","type":"MapCard","props":{"title":"Nearby"}}]}}`,
		},
		wrong: `{"op":"setValue","target":"@note","path":"/props/maxLines","value":"two"}`, finding: "maxLines",
		repair: `{"op":"setValue","target":"@note","path":"/props/maxLines","value":2}`,
		// Putting one node around another is one change: neither half stands alone.
		changes: []string{"replaceNode plugins/welcome/pages/places.page.json"},
	},
	prompts.Graph: {
		sample: "features", focus: brief.Focus{Plugin: "tasks"}, prompt: "Count a visit and say how many there were", need: `"setState","showSnackbar"`,
		good: []string{`{"op":"createDocument","plugin":"tasks","document":{"id":"@visit","kind":"actionGraph","key":"visit","steps":[` +
			`{"id":"count","action":"setState","input":{"path":"app.visits","value":{"$expr":"app.visits + 1"}},"onSuccess":"say"},` +
			`{"id":"say","action":"showSnackbar","input":{"message":{"$expr":"\"Visits: \" + string(app.visits)"}}}]}}`},
		wrong: `{"op":"upsertEntry","target":"@visit","list":"steps","entry":{"id":"say","action":"showSnackbar","input":{"text":"Counted"}}}`, finding: "text",
		repair:  `{"op":"upsertEntry","target":"@visit","list":"steps","entry":{"id":"say","action":"showSnackbar","input":{"message":"Counted"}}}`,
		changes: []string{"createDocument plugins/tasks/actions/visit.graph.json"},
	},
	prompts.Mock: {
		sample: "features", document: "plugins/tasks/plugin.json", focus: brief.Focus{Plugin: "tasks"}, prompt: "Tasks of a move to a new flat", need: `"data tasks"`,
		names: map[string]string{"tasks": `"id":"(n\d+)","name":"tasks"`},
		good: []string{`{"op":"setValue","target":"{{tasks}}","path":"/mock","value":[{"title":"Pack the kitchen","done":true,"priority":"high","note":null},` +
			`{"title":"Return the keys","done":false,"priority":"low"}]}`},
		wrong: `{"op":"setValue","target":"{{tasks}}","path":"/mock","value":[{"title":"Pack","done":"yes","priority":"high"}]}`, finding: "done",
		repair:  `{"op":"setValue","target":"{{tasks}}","path":"/mock","value":[{"title":"Pack","done":true,"priority":"high"}]}`,
		changes: []string{"upsertEntry plugins/tasks/plugin.json"},
	},
	prompts.Plugin: {
		sample: "features", files: map[string]string{"plugins/shop/plugin.json": shopManifest, "plugins/shop/pages/home.page.json": shopHome},
		focus: brief.Focus{Plugin: "shop"}, prompt: "Show our products, and one with its price", need: `"ListView","ListTile","navigate"`,
		names: map[string]string{"home": `shop/home: route shop\(\), still empty with the root (n\d+), entry page`, "shop": `(n\d+) shop "Shop"`},
		good: []string{
			`{"op":"upsertEntry","target":"{{shop}}","list":"dataSources","entry":{"name":"products","kind":"static","type":"list<string>","mock":["Tea","Coffee"],"config":{"value":["Tea","Coffee"]}}}`,
			`{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"product","route":"product","pageKind":"screen","title":"Product","params":[{"name":"name","type":"string","required":true,"mock":"Tea"}],` +
				`"root":{"type":"Scaffold","slots":{"appBar":{"type":"AppBar","slots":{"title":{"type":"Text","props":{"data":{"$expr":"params.name"}}}}},"body":{"id":"@price","type":"Text","props":{"data":"Price: 4.50"}}}}}}`,
			`{"op":"replaceNode","target":"{{home}}","node":{"id":"{{home}}","type":"Scaffold","slots":{"body":{"type":"ListView","props":{"items":{"$expr":"data.products.value ?? []"}},"slots":{"item":{"type":"ListTile",` +
				`"slots":{"title":{"type":"Text","props":{"data":{"$expr":"item"}}}},"events":{"onTap":{"steps":[{"id":"open","action":"navigate","input":{"route":"product","params":{"name":{"$expr":"item"}}}}]}}}}}}}}`,
		},
		wrong: `{"op":"setValue","target":"@price","path":"/props/data","value":{"$expr":"params.price"}}`, finding: "price",
		repair:  `{"op":"setValue","target":"@price","path":"/props/data","value":"Price: 5.00"}`,
		changes: []string{"createDocument plugins/shop/pages/product.page.json", "upsertEntry plugins/shop/plugin.json", "insertNode plugins/shop/pages/home.page.json"},
	},
}

// request returns the request of a replay.
func (r replay) request(t *testing.T, task prompts.Task, format provider.Format) loop.Request {
	t.Helper()
	req := page(t, r.prompt)
	req.Task, req.Files, req.Focus, req.Model.Profile.Format = task, aitest.Sample(t, r.sample), r.focus, format
	for name, text := range r.files {
		req.Files[name] = []byte(text)
	}
	if r.document != "" {
		var doc struct{ ID string }
		if err := json.Unmarshal(req.Files[r.document], &doc); err != nil {
			t.Fatal(err)
		}
		req.Focus.Document = doc.ID
	}
	return req
}

// answer writes a final answer.
func answer(operations ...string) string { return head + strings.Join(operations, ",") + tail }

// Every task is done with a model that is held to the schema and with one
// that only promises JSON, at once and after a repair (AI-002, AI-003).
//
// Verifies: AI-002, AI-003, AI-010.
func TestEveryTaskIsReplayedInBothModes_AI_010(t *testing.T) {
	for _, task := range prompts.Tasks() {
		r, ok := replays[task]
		if !ok {
			t.Errorf("the task %s has no replay", task)
			continue
		}
		for _, format := range []provider.Format{provider.FormatStrict, provider.FormatJSON} {
			t.Run(string(task)+"/"+string(format), func(t *testing.T) {
				need := `{"kind":"need","items":[` + r.need + `]}`
				m := reader{Model: aitest.Say(need, answer(r.good...)), t: t, names: r.names}
				res, err := newRunner(t).Run(t.Context(), m, check(), limits.Defaults(), r.request(t, task, format), loop.Hooks{})
				if err != nil {
					t.Fatalf("%v\n%v\n%s", err, res.Errors, m.Last())
				}
				if res.Calls != 2 || res.Repairs != 0 || m.Asked[0].Format != format || !strings.HasPrefix(res.PromptVersion, string(task)+"-") {
					t.Errorf("%d calls, %d repairs, format %s, prompt %s\n%s", res.Calls, res.Repairs, m.Asked[0].Format, res.PromptVersion, m.Last())
				}
				if strings.Contains(m.Last(), "There is no ") {
					t.Errorf("the model asked for something it could know:\n%s", m.Last())
				}
				r.reviewed(t, res)

				m = reader{Model: aitest.Say(need, answer(append(slices.Clone(r.good), r.wrong)...), answer(r.repair)), t: t, names: r.names}
				if res, err = newRunner(t).Run(t.Context(), m, check(), limits.Defaults(), r.request(t, task, format), loop.Hooks{}); err != nil {
					t.Fatalf("%v\n%v\n%s", err, res.Errors, m.Last())
				}
				if res.Repairs != 1 || !strings.Contains(m.Last(), r.finding) {
					t.Errorf("%d repairs, and the model must learn of %q:\n%s", res.Repairs, r.finding, m.Last())
				}
				r.reviewed(t, res)
			})
		}
	}
}

// reviewed compares the changes a person is shown.
func (r replay) reviewed(t *testing.T, res *loop.Result) {
	t.Helper()
	var got []string
	for _, c := range res.Changes {
		if line := c.Op + " " + c.File; !slices.Contains(got, line) {
			got = append(got, line)
		}
	}
	if !slices.Equal(got, r.changes) {
		t.Errorf("the changes are\n%s", strings.Join(got, "\n"))
	}
}
