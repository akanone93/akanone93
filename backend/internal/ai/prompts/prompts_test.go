// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package prompts_test

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/santhosh-tekuri/jsonschema/v6"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/frame"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

var update = flag.Bool("update", false, "write the golden files anew")

// load returns the prompts of this build and its frame.
func load(t *testing.T) (*prompts.Prompts, *frame.Frame) {
	t.Helper()
	f, err := frame.New()
	if err != nil {
		t.Fatal(err)
	}
	p, err := prompts.New(f)
	if err != nil {
		t.Fatal(err)
	}
	return p, f
}

// golden compares a text with its file, so that every change of what a
// model is told shows in a review.
func golden(t *testing.T, name, got string) {
	t.Helper()
	file := filepath.Join("testdata", name+".txt")
	if *update {
		if err := os.WriteFile(file, []byte(got), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(file) //nolint:gosec // a file of this package
	if err != nil {
		t.Fatal(err)
	}
	if got != string(want) {
		t.Errorf("%s differs; if that is meant, raise the version of the template and run the test with -update:\n%s", file, got)
	}
}

// Verifies: AI-004, AI-051.
func TestTheInstructions_AI_051(t *testing.T) {
	p, f := load(t)
	system := p.System()
	own, rest, _ := strings.Cut(system, f.Structure())
	golden(t, "system", own)
	for name, part := range map[string]string{"functions": f.Functions(), "index": f.Index()} {
		if !strings.Contains(rest, part) {
			t.Errorf("the instructions lack the %s", name)
		}
	}
	for _, task := range prompts.Tasks() {
		if v := p.Version(task); !regexp.MustCompile(`^` + string(task) + `-\d+\.\d+\+[0-9a-f]{12}$`).MatchString(v) {
			t.Errorf("version %q", v)
		}
	}
	if again, _ := load(t); again.System() != system || again.Version(prompts.Page) != p.Version(prompts.Page) {
		t.Error("the instructions of a build must not change, or no provider can cache them")
	}
}

// Verifies: AI-004.
func TestTheMessages_AI_004(t *testing.T) {
	p, _ := load(t)
	must := func(text string, err error) string {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
		return text
	}
	base := prompts.Request{Project: "# The project\nApp n1 \"Shop\"", Plugin: "shop", Locale: "en", Rounds: 4, Prompt: "  Show the orders \n"}
	with := func(task prompts.Task, document, kind string, images int, selection ...string) string {
		r := base
		r.Task, r.Document, r.Kind, r.Images, r.Selection = task, document, kind, images, selection
		return must(p.Request(r))
	}
	golden(t, "messages", strings.Join([]string{
		with(prompts.Page, "", "", 0),
		with(prompts.Page, "p1", "page", 1),
		with(prompts.Edit, "p1", "page", 2, "n3", "n4"),
		with(prompts.Graph, "", "", 0),
		with(prompts.Graph, "g1", "actionGraph", 0),
		with(prompts.Mock, "p1", "page", 0),
		with(prompts.Plugin, "", "", 1),
		must(p.Request(prompts.Request{
			Task: prompts.Page, Document: "p1", Kind: "page", Project: base.Project, Plugin: "shop", Locale: "en", Rounds: 4,
			Earlier: []string{"Show the\n  orders", "Add a search"}, Prompt: "Make the header smaller",
		})),
		must(p.Details("widget Card: A card", []string{"Kard", "p9"}, false)),
		must(p.Details("widget Card: A card", nil, true)),
		must(p.Repair(prompts.Repair{Broken: "the JSON ends in the middle", Applied: 2})),
		must(p.Repair(prompts.Repair{Refused: []prompts.Refused{{Operation: 2, Message: "there is no n99"}}})),
		must(p.Repair(prompts.Repair{Findings: []string{"n5 at /props/data: no such state"}, More: 3, Details: "widget Text: Text"})),
		must(p.Repair(prompts.Repair{Refused: []prompts.Refused{{Operation: 1, Message: "there is no n99"}}, Findings: []string{"n5: no such state"}})),
		must(p.Continue(0)),
		must(p.Continue(7)),
	}, "\n----------\n"))

	for name, r := range map[string]prompts.Request{
		"an unknown task":                 {Task: "poem"},
		"an edit of nothing":              {Task: prompts.Edit, Document: "p1"},
		"example data without a document": {Task: prompts.Mock},
		"pages of no plugin":              {Task: prompts.Plugin},
	} {
		if _, err := p.Request(r); err == nil {
			t.Errorf("%s is refused", name)
		}
	}
}

// answers returns the schema of an answer.
func answers(t *testing.T) *jsonschema.Schema {
	t.Helper()
	doc, err := jsonschema.UnmarshalJSON(bytes.NewReader(schema.AnswerSchema()))
	if err != nil {
		t.Fatal(err)
	}
	c := jsonschema.NewCompiler()
	if err := c.AddResource("answer.json", doc); err != nil {
		t.Fatal(err)
	}
	s, err := c.Compile("answer.json")
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// fill completes the shortened examples of the instructions.
var fill = strings.NewReplacer(`"document":{…}`, `"document":{"kind":"page"}`, `"node":{…}`, `"node":{"type":"Text"}`, `"entry":{…}`, `"entry":{"name":"a"}`,
	`[…]`, `[]`)

// Every example a model reads must be right, or it learns the mistake.
//
// Verifies: AI-002, AI-004.
func TestTheExamplesFollowTheSchema_AI_004(t *testing.T) {
	p, _ := load(t)
	s := answers(t)
	operations := map[string]bool{}
	inline, _, _ := strings.Cut(p.System(), "# An example")
	for line := range strings.Lines(inline) {
		var doc map[string]any
		if !strings.HasPrefix(line, `{"op":`) && !strings.HasPrefix(line, `{"kind":"need"`) && !strings.HasPrefix(line, `{"kind":"final","summary":"Added …"`) {
			continue
		}
		if err := json.NewDecoder(strings.NewReader(fill.Replace(line))).Decode(&doc); err != nil {
			t.Errorf("%v: %s", err, line)
			continue
		}
		if op, ok := doc["op"].(string); ok {
			operations[op] = true
			doc = map[string]any{"kind": "final", "summary": "x", "operations": []any{doc}}
		}
		if err := s.Validate(doc); err != nil {
			t.Errorf("%v: %s", err, line)
		}
	}
	for op := range strings.FieldsSeq("createDocument insertNode replaceNode moveNode setValue unsetValue deleteNode upsertEntry removeEntry") {
		if !operations[op] {
			t.Errorf("the instructions do not explain %s", op)
		}
	}
}

// Verifies: AI-002, AI-004.
func TestTheWorkedExampleIsAGoodAnswer_AI_004(t *testing.T) {
	data, err := os.ReadFile("example.json")
	if err != nil {
		t.Fatal(err)
	}
	var answer map[string]any
	if err := json.Unmarshal(bytes.Replace(data, []byte(`"plugin":"shop"`), []byte(`"plugin":"tasks"`), 1), &answer); err != nil {
		t.Fatal(err)
	}
	if err := answers(t).Validate(answer); err != nil {
		t.Error(err)
	}
	files := aitest.Sample(t, "features")
	schemas, err := ops.NewSchemas()
	if err != nil {
		t.Fatal(err)
	}
	base, err := ops.NewProject(schemas, files, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	editor := ops.NewEditor(base, ops.NewAliases(base, aitest.IDs()))
	operations, _ := answer["operations"].([]any)
	if problems, err := editor.Apply(operations); err != nil || len(problems) > 0 {
		t.Fatalf("%v, %+v", err, problems)
	}
	written, _, err := editor.Project().Changed(base)
	if err != nil {
		t.Fatal(err)
	}
	opts := compiler.DefaultOptions()
	opts.Mode, opts.Draft, opts.ValidateOnly = compiler.Development, true, true
	before := len(compile(files, opts))
	for file, content := range written {
		files[file] = content
	}
	if after := compile(files, opts); len(after) != before {
		t.Errorf("the example has errors: %v", after)
	}
}

// compile returns the errors of a project.
func compile(files map[string][]byte, opts compiler.Options) []string {
	fsys := fstest.MapFS{}
	for name, data := range files {
		fsys[name] = &fstest.MapFile{Data: data}
	}
	var out []string
	for _, d := range compiler.Compile(fsys, opts).Diagnostics {
		if d.Severity == plxerr.SeverityError {
			out = append(out, d.File+d.Path+": "+d.Message)
		}
	}
	return out
}
