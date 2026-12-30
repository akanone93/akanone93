// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package readiness

import (
	"io/fs"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
)

const (
	overview = `# Plan
| Parked rows | Why |
|---|---|
| PAY-001 | later |

| Role | Holds | Works on | Must never |
|---|---|---|---|
| ` + "`LEAD`" + ` | me | plan | – |
| ` + "`P-AI`" + ` | it | AI | – |

| No. | Question | Recommendation | Needed for | State |
|---|---|---|---|---|
| D-01 | May I? | Yes | G0 | answered: yes |
| D-02 | Which key? | One | FPL-01 | open |
`
	found = `# Findings
| Section of the open findings | Tasks |
|---|---|
| Doors of the guard | FWA-01 HRD-01 |
`
	open = "## Doors of the guard (found 2026-12-24)\n\n- One door stays open (see ARC).\n"

	stages = `# Stages
| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| BAS-01 | Save | P-AI | — | S | done | QA-001 |
| FPL-01 | Build | P-AI | BAS-01 D-02 | L | open | AI-001–003 |
| FWA-01 | Connect | LEAD | BAS-01 | L | doing | ARC-001 |
| HRD-01 | Review | LEAD | G1 | XL | open | review: ARC |
| DOC-01 | Plan the manuals | LEAD | early BAS-01 | S | open | — |

### BAS-01 — Save
### FPL-01 and FWA-01 — Build
### HRD-01 — Review
### DOC-01 — Manuals
`
	orders = `# Sessions
### ` + "`LEAD`" + `
**Order:** FWA-01 HRD-01 DOC-01
### ` + "`P-AI`" + `
**Order:** BAS-01 FPL-01
`
	platform = "| `QA-001` | P0 | MUST | Tested. | DONE |\n" +
		"| `AI-001` | P12 | MUST | One. | WIP |\n" +
		"| `AI-003` | P12 | MUST | Three. | SPEC |\n" +
		"| `PAY-001` | P13 | MUST | Paid. | SPEC |\n" +
		"> **BND-000** `P2` **MUST** — only grow.\n"
	wallet = "| `ARC-001` | Whole. | U | High | SPEC |\n| `ARC-002` | Built. | U | High | WIP |\n"
)

// edit is one change of the valid plan or repository.
type edit struct{ file, old, new string }

func files(t *testing.T, edits ...edit) (plan, root fstest.MapFS) {
	t.Helper()
	text := map[string]string{
		"README.md": overview, "stages.md": stages, "sessions.md": orders, "findings.md": found,
		walletFindings: open,
		platformSpec:   platform, walletDocs + "/architecture.md": wallet,
		walletDocs + "/" + walletExample: "| `LED-012` | An example. | U | High | SPEC |\n",
	}
	for _, e := range edits {
		if strings.Count(text[e.file], e.old) != 1 {
			t.Fatalf("%q does not stand once in %s", e.old, e.file)
		}
		text[e.file] = strings.Replace(text[e.file], e.old, e.new, 1)
	}
	plan, root = fstest.MapFS{}, fstest.MapFS{}
	for name, content := range text {
		if strings.Contains(name, "/") {
			root[name] = &fstest.MapFile{Data: []byte(content)}
		} else {
			plan[name] = &fstest.MapFile{Data: []byte(content)}
		}
	}
	return plan, root
}

func load(t *testing.T, planFS, root fs.FS) (*Plan, *Repository, []string) {
	t.Helper()
	plan, problems, err := Parse(planFS)
	if err != nil {
		t.Fatalf("Parse: %v", err)
	}
	repo, err := Load(root)
	if err != nil {
		t.Fatalf("Load: %v", err)
	}
	return plan, repo, append(problems, Check(plan, repo)...)
}

func TestAPlanThatKeepsTheRulesHasNoProblem(t *testing.T) {
	t.Parallel()
	planFS, root := files(t)
	if _, _, problems := load(t, planFS, root); len(problems) != 0 {
		t.Fatalf("problems = %q", problems)
	}
}

func TestEveryBrokenRuleIsNamed(t *testing.T) {
	t.Parallel()
	const s, r, o = "stages.md", "README.md", "sessions.md"
	spec, docs := platformSpec, walletDocs+"/architecture.md"
	cases := map[string]struct {
		edits []edit
		want  string
	}{
		"open row without a task":     {[]edit{{s, "AI-001–003", "AI-001"}}, "AI-003 is SPEC and belongs to no task"},
		"new row without a task":      {[]edit{{spec, "| `AI-003`", "| `AI-004` | P12 | MUST | Four. | SPEC |\n| `AI-003`"}}, "AI-004 is SPEC and belongs to no task"},
		"row of two tasks":            {[]edit{{s, "doing | ARC-001", "doing | ARC-001 AI-001"}}, "AI-001 belongs to FPL-01 and to FWA-01"},
		"parked row with a task":      {[]edit{{r, "| PAY-001", "| PAY-001 AI-001"}}, "AI-001 belongs to FPL-01 and to the parked rows"},
		"unknown row":                 {[]edit{{s, "QA-001", "QA-009"}}, "BAS-01 names QA-009, which is no requirement"},
		"range that runs backwards":   {[]edit{{s, "AI-001–003", "AI-003–001 AI-001 AI-003"}}, "FPL-01 names AI-003–001"},
		"done task with an open row":  {[]edit{{spec, "Tested. | DONE", "Tested. | WIP"}}, "BAS-01 is done, but QA-001 is WIP"},
		"area nobody reviews":         {[]edit{{s, "review: ARC", "—"}}, "ARC-002 is WIP and no task reviews ARC"},
		"area reviewed twice":         {[]edit{{s, "review: ARC", "review: ARC ARC"}}, "HRD-01 and HRD-01 review ARC"},
		"id in both specifications":   {[]edit{{docs, "ARC-002", "QA-001"}}, "QA-001 stands in both specifications"},
		"security before features":    {[]edit{{s, "LEAD | G1 |", "LEAD | BAS-01 |"}}, "HRD-01 does not wait for G1 and is not marked early"},
		"feature after security":      {[]edit{{s, "LEAD | BAS-01 | L", "LEAD | HRD-01 | L"}}, "waits for itself"},
		"feature after documents":     {[]edit{{s, "LEAD | BAS-01 | L", "LEAD | DOC-01 | L"}}, "FWA-01 belongs to G1 and waits for DOC-01 of G3"},
		"task waits for its own gate": {[]edit{{s, "early BAS-01", "early G3"}}, "DOC-01 waits for itself"},
		"unknown dependency":          {[]edit{{s, "LEAD | BAS-01 | L", "LEAD | BAS-07 | L"}}, "FWA-01 waits for BAS-07, which does not exist"},
		"done before its condition":   {[]edit{{s, "P-AI | — | S", "P-AI | D-02 | S"}}, "BAS-01 is done, but D-02 is not"},
		"number used twice":           {[]edit{{s, "| FWA-01 | Connect", "| FPL-01 | Connect"}}, "FPL-01 stands twice"},
		"unknown role":                {[]edit{{s, "Connect | LEAD", "Connect | NOBODY"}}, `FWA-01 belongs to "NOBODY", which is no role`},
		"unknown size":                {[]edit{{s, "| BAS-01 | L | doing", "| BAS-01 | XS | doing"}}, `FWA-01 has the size "XS"`},
		"unknown state":               {[]edit{{s, "L | doing", "L | nearly"}}, `FWA-01 has the state "nearly"`},
		"task without a description":  {[]edit{{s, "### HRD-01 — Review\n", ""}}, "no heading describes HRD-01"},
		"cell too much":               {[]edit{{s, "| XL | open |", "| XL | open | x |"}}, "8 cells instead of 7"},
		"decision without a state":    {[]edit{{r, "answered: yes", "maybe"}}, `state "maybe" of D-01 is neither open nor answered`},
		"decision nobody waits for":   {[]edit{{r, "| FPL-01 | open", "| FWA-01 | open"}}, "D-02 is needed for FWA-01, which does not wait for it"},
		"decision for nothing known":  {[]edit{{r, "| FPL-01 | open", "| FPL-09 | open"}}, "D-02 is needed for FPL-09, which does not exist"},
		"session lacks its task":      {[]edit{{o, "FWA-01 HRD-01", "HRD-01"}}, "the order of LEAD lacks FWA-01"},
		"finding without a task":      {[]edit{{walletFindings, "- One door", "## New (found today)\n- One door"}}, `"New" belongs to no task`},
		"finding that is closed":      {[]edit{{walletFindings, "## Doors of the guard", "## Doors"}}, `"Doors of the guard" is no open finding`},
		"finding of an unknown task":  {[]edit{{"findings.md", "HRD-01", "HRD-09"}}, "belongs to HRD-09, which does not exist"},
		"finding of done tasks":       {[]edit{{"findings.md", "FWA-01 HRD-01", "BAS-01"}}, `every task of "Doors of the guard" is done`},
		"session has a foreign task":  {[]edit{{o, "BAS-01 FPL-01", "BAS-01 FPL-01 DOC-01"}}, "the order of P-AI names DOC-01"},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			planFS, root := files(t, c.edits...)
			_, _, problems := load(t, planFS, root)
			if !slices.ContainsFunc(problems, func(p string) bool { return strings.Contains(p, c.want) }) {
				t.Fatalf("problems = %q, want one with %q", problems, c.want)
			}
		})
	}
}

func TestARepositoryWithoutTheWalletIsRead(t *testing.T) {
	t.Parallel()
	_, root := files(t)
	delete(root, walletDocs+"/architecture.md")
	delete(root, walletDocs+"/"+walletExample)
	delete(root, walletFindings)
	repo, err := Load(root)
	if err != nil {
		t.Fatalf("Load: %v", err)
	}
	if len(repo.Requirements) != 4 || len(repo.Sections) != 0 {
		t.Fatalf("repository = %v, want the four rows with a status and no finding", repo)
	}
}

func TestTheReportNamesWhatCanStart(t *testing.T) {
	t.Parallel()
	planFS, root := files(t)
	plan, repo, _ := load(t, planFS, root)
	all := Report(plan, repo.Requirements, "")
	for _, want := range []string{"G0 open", "G1 closed   2 tasks,   1 in work,   0 done", "LEAD        FWA-01 DOC-01\n"} {
		if !strings.Contains(all, want) {
			t.Errorf("report lacks %q:\n%s", want, all)
		}
	}
	if strings.Contains(all, "P-AI ") {
		t.Errorf("P-AI can start nothing while D-02 is open:\n%s", all)
	}
	want := "done   BAS-01 S  Save\nwaits  FPL-01 L  Build (after D-02)\n"
	if got := Report(plan, repo.Requirements, "P-AI"); got != want {
		t.Errorf("order of P-AI = %q, want %q", got, want)
	}
}
