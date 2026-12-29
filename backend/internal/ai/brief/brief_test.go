// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package brief_test

import (
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/brief"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

var update = flag.Bool("update", false, "write the golden files anew")

// project is a sample project with its brief's input.
type project struct {
	files   map[string][]byte
	project *ops.Project
	aliases *ops.Aliases
}

// open parses a project's files.
func open(t testing.TB, files map[string][]byte) project {
	t.Helper()
	schemas, err := ops.NewSchemas()
	if err != nil {
		t.Fatal(err)
	}
	p, err := ops.NewProject(schemas, files, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	return project{files: files, project: p, aliases: ops.NewAliases(p, aitest.IDs())}
}

// brief describes the project.
func (p project) brief(t testing.TB, focus brief.Focus, budget int) *brief.Brief {
	t.Helper()
	b, err := brief.New(brief.Input{
		Project: p.project, Aliases: p.aliases, Files: p.files, Focus: focus, Budget: budget,
		Depth: int(limits.Defaults().Get(limits.DocumentJSONDepth)),
	})
	if err != nil {
		t.Fatal(err)
	}
	return b
}

// id returns the identifier of a document.
func (p project) id(t testing.TB, file string) string {
	t.Helper()
	d := p.project.Document(file)
	if d == nil {
		t.Fatalf("there is no %s", file)
	}
	return d.ID()
}

// Focuses of the two projects with golden files.
func tasksList(t testing.TB, p project) brief.Focus {
	t.Helper()
	return brief.Focus{Plugin: "tasks", Document: p.id(t, "plugins/tasks/pages/list.page.json")}
}

func bankLogin(t testing.TB, p project) brief.Focus {
	t.Helper()
	return brief.Focus{Plugin: "banking", Document: p.id(t, "plugins/banking/pages/login.page.json")}
}

// overview writes the overview.
func overview(t testing.TB, b *brief.Brief) string {
	t.Helper()
	text, err := b.Overview()
	if err != nil {
		t.Fatal(err)
	}
	return text
}

// golden compares a text with its file.
func golden(t *testing.T, name, got string) {
	t.Helper()
	file := filepath.Join("testdata", name)
	if *update {
		if err := os.WriteFile(file, []byte(got), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(file) //nolint:gosec // G304: a file of this test.
	if err != nil {
		t.Fatal(err)
	}
	if string(want) != got {
		t.Errorf("%s differs; run the test with -update and review the change", file)
	}
}

// Verifies: AI-004.
func TestOverviewNamesWhatTheProjectHas_AI_004(t *testing.T) {
	t.Parallel()
	features := open(t, aitest.Sample(t, "features"))
	golden(t, "features.txt", overview(t, features.brief(t, tasksList(t, features), 60_000)))
	bank := open(t, aitest.Sample(t, "plux_bank"))
	golden(t, "bank.txt", overview(t, bank.brief(t, bankLogin(t, bank), 60_000)))
}

// Verifies: AI-004.
//
// What a request cannot refer to is not offered: a private component or
// graph of another plugin.
func TestOverviewLeavesOutWhatIsPrivate_AI_004(t *testing.T) {
	t.Parallel()
	p := open(t, aitest.Sample(t, "features"))
	text := overview(t, p.brief(t, brief.Focus{}, 60_000))
	for _, private := range []string{"tasks/row", "guard", "plugin.filter", "data.tasks"} {
		if strings.Contains(text, private) {
			t.Errorf("%s belongs to the plugin and is offered to the app", private)
		}
	}
	for _, shared := range []string{"c1 badge", "route tasks()", "app.visits: int"} {
		if !strings.Contains(text, shared) {
			t.Errorf("%s is missing", shared)
		}
	}
}

// Verifies: AI-004.
func TestOverviewFitsItsBudget_AI_004(t *testing.T) {
	t.Parallel()
	for _, budget := range []int{4_000, 8_000, 16_000} {
		p := open(t, aitest.Sample(t, "plux_bank"))
		focus := bankLogin(t, p)
		login := p.project.Document("plugins/banking/pages/login.page.json").Tree
		focus.Nodes = []string{login["root"].(map[string]any)["id"].(string)}
		text := overview(t, p.brief(t, focus, budget))
		// A list always shows its first line, so a tiny budget is passed by a little.
		if len(text) > budget*5/4 {
			t.Errorf("a budget of %d gave %d bytes", budget, len(text))
		}
		if budget == 4_000 && !strings.Contains(text, "The nodes in outline") {
			t.Error("the page does not fit and must be an outline")
		}
		if !strings.Contains(text, "# The selection: n4") {
			t.Error("the selection is missing")
		}
		if budget < 16_000 && !strings.Contains(text, `more; to find some, ask for "texts" and a word`) {
			t.Errorf("a cut list must say how to get the rest:\n%s", text)
		}
	}
}

// Verifies: AI-004.
func TestDetailsShowOneItemInFull_AI_004(t *testing.T) {
	t.Parallel()
	bank, features := open(t, aitest.Sample(t, "plux_bank")), open(t, aitest.Sample(t, "features"))
	b, f := bank.brief(t, bankLogin(t, bank), 60_000), features.brief(t, tasksList(t, features), 60_000)
	overview(t, b)
	overview(t, f)
	tests := []struct {
		in    project
		b     *brief.Brief
		asked string
		want  []string
	}{
		{bank, b, "p1", []string{"## page p1 banking/dashboard", `"kind":"page"`}},
		{bank, b, "banking/dashboard", []string{"## page p1 banking/dashboard"}},
		{bank, b, "dashboard", []string{"## page p1 banking/dashboard"}},
		{bank, b, "page dashboard", []string{"## page p1 banking/dashboard"}},
		{bank, b, "n9", []string{"## n9 in page p3 banking/login", `"testId":"login-title"`}},
		{bank, b, "bank.transferFee", []string{"## function bank.transferFee", "input: {", `"amount"`, "output: {"}},
		{bank, b, "texts iban", []string{"## texts", "tr.iban", "transfer.error.iban"}},
		{bank, b, "login.title", []string{`login.title "Welcome back"`}},
		{bank, b, "t5", []string{`login.title "Welcome back"`}},
		{bank, b, "types", []string{"LoginInput = {", "Notification = {"}},
		{bank, b, "Account", []string{"Account = {"}},
		{bank, b, "accounts", []string{"data.accounts: list<Account>"}},
		{bank, b, "color.primary", []string{`"#0B3D91"`}},
		{bank, b, "banking", []string{"## plugin n2 banking", `"dataSources":[`}},
		{features, f, "badge", []string{"## component c1 badge", `"slots":[`}},
		{features, f, "components row", []string{"## component c2 tasks/row"}},
		{features, f, "guard", []string{"## actionGraph g1 tasks/guard", `"steps":[`}},
		{features, f, "logo", []string{"a1 logo image/png"}},
		{features, f, "native map", []string{"widget StoreMap(zoom: double)"}},
	}
	for _, tt := range tests {
		text, unknown, err := tt.b.Details(tt.in.project, []string{tt.asked})
		if err != nil || len(unknown) != 0 {
			t.Errorf("%s: unknown %v, %v", tt.asked, unknown, err)
		}
		for _, want := range tt.want {
			if !strings.Contains(text, want) {
				t.Errorf("%s: %q is missing in\n%s", tt.asked, want, text)
			}
		}
	}
	text, unknown, err := b.Details(bank.project, []string{"Text", "n999", "texts nothing-like-this", "../app", "p1"})
	if err != nil || strings.Join(unknown, ",") != "Text,n999,texts nothing-like-this,../app" || !strings.Contains(text, "## page p1") {
		t.Errorf("got %q unknown, %v", unknown, err)
	}
}

// Verifies: AI-004.
func TestALargeDocumentIsOutlined_AI_004(t *testing.T) {
	t.Parallel()
	files := aitest.Sample(t, "starter")
	var rows []string
	for i := range 3_000 {
		rows = append(rows, fmt.Sprintf(`{"id":"0199f000-0000-7000-8000-%012x","type":"Padding","slots":{"child":{"id":"0199f000-0000-7000-8001-%012x","type":"Text","props":{"data":"row %d"}}}}`, i, i, i))
	}
	const file = "plugins/welcome/pages/big.page.json"
	files[file] = []byte(`{"kind":"page","schemaVersion":"1.0.0","id":"0199f000-0000-7000-8002-000000000001","key":"big","title":"Big","pageKind":"screen",` +
		`"root":{"id":"0199f000-0000-7000-8002-000000000002","type":"Column","children":[{"id":"0199f000-0000-7000-8002-000000000003","type":"Column","children":[` +
		strings.Join(rows, ",") + `]},{"id":"0199f000-0000-7000-8002-000000000004","type":"Divider"}]}}`)
	p := open(t, files)
	focus := brief.Focus{Plugin: "welcome", Document: p.id(t, file), Nodes: []string{"0199f000-0000-7000-8000-000000000007"}}
	text := overview(t, p.brief(t, focus, 40_000))
	if len(text) > 40_000 {
		t.Errorf("the overview has %d bytes", len(text))
	}
	for _, want := range []string{"Column (6000 nodes inside)", " Divider", `"data":"row 7"`} {
		if !strings.Contains(text, want) {
			t.Errorf("%q is missing", want)
		}
	}
}

// secret looks like a credential. It is put together here, so that no
// scanner takes this file for a leak.
var secret = "AKIA" + strings.Repeat("Q", 16)

// Verifies: AI-040.
func TestACredentialStopsTheRequest_AI_040(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name, file, old, with string
	}{
		{"a prop", "plugins/tasks/pages/list.page.json", `"hidden"`, `"` + secret + `"`},
		{"a mock", "plugins/tasks/pages/list.page.json", `"Plan"`, `"` + secret + `"`},
		{"a text", "translations/en.json", `Nothing to do`, secret},
		{"a description", "app.json", `"A task was marked done."`, `"` + secret + `"`},
		{"a token", "theme.json", `"Inter"`, `"` + secret + `"`},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			files := aitest.Sample(t, "features")
			changed := strings.Replace(string(files[tt.file]), tt.old, tt.with, 1)
			if changed == string(files[tt.file]) {
				t.Fatalf("%s does not hold %s", tt.file, tt.old)
			}
			files[tt.file] = []byte(changed)
			p := open(t, files)
			_, err := p.brief(t, tasksList(t, p), 60_000).Overview()
			if code, _ := plxerr.CodeOf(err); code != plxerr.AISecretInText {
				t.Errorf("got %v", err)
			}
			if err != nil && strings.Contains(err.Error(), secret) {
				t.Error("the error repeats the credential")
			}
		})
	}
}
