// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops_test

import (
	"encoding/json"
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/aitest"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
)

// samples is the directory of the sample projects.
const samples = "../../../../schema/testdata/documents"

// fixture is a sample project with an editor and aliases for all of it.
type fixture struct {
	schemas *ops.Schemas
	base    *ops.Project
	aliases *ops.Aliases
	editor  *ops.Editor
}

// load reads a sample project.
func load(t *testing.T, name string) *fixture {
	t.Helper()
	return build(t, aitest.Sample(t, name))
}

// build makes a fixture of files.
func build(t *testing.T, files map[string][]byte) *fixture {
	t.Helper()
	schemas, err := ops.NewSchemas()
	if err != nil {
		t.Fatal(err)
	}
	base, err := ops.NewProject(schemas, files, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	f := &fixture{schemas: schemas, base: base}
	n := 0
	f.aliases = ops.NewAliases(base, func() (string, error) {
		n++
		return fmt.Sprintf("0199f000-0000-7000-8000-%012x", n), nil
	})
	f.editor = ops.NewEditor(base, f.aliases)
	return f
}

// apply applies operations written as JSON and returns the problems.
func (f *fixture) apply(t *testing.T, operations string) []ops.Problem {
	t.Helper()
	v, err := jcs.Parse([]byte(operations), 64)
	if err != nil {
		t.Fatalf("%v\n%s", err, operations)
	}
	list, ok := v.([]any)
	if !ok {
		t.Fatalf("not a list of operations: %s", operations)
	}
	problems, err := f.editor.Apply(list)
	if err != nil {
		t.Fatal(err)
	}
	return problems
}

// must applies operations that all have to apply.
func (f *fixture) must(t *testing.T, operations string) {
	t.Helper()
	if problems := f.apply(t, operations); len(problems) > 0 {
		t.Fatalf("problems: %+v", problems)
	}
}

// diff returns the changes so far, having checked that accepting all of them
// gives the edited project.
func (f *fixture) diff(t *testing.T) []ops.Change {
	t.Helper()
	changes := ops.Diff(f.base, f.editor.Project())
	// A stored proposal is JSON; what is read back must work the same.
	data, err := json.Marshal(changes)
	if err != nil {
		t.Fatal(err)
	}
	stored, err := ops.ParseChanges(data)
	if err != nil {
		t.Fatal(err)
	}
	got, conflicts := ops.Accept(f.base, stored, func(ops.Change) bool { return true })
	if len(conflicts) > 0 {
		t.Fatalf("conflicts: %+v\n%s", conflicts, summary(changes))
	}
	equal(t, got, f.editor.Project(), changes)
	indexed(t, f.base, got)
	return changes
}

// indexed checks that an accepted project knows where each node stands, in
// every document that changed, and forgot the nodes that are gone.
func indexed(t *testing.T, base, got *ops.Project) {
	t.Helper()
	stands := map[string]string{}
	for _, n := range nodes(got) {
		stands[n.id] = n.file
	}
	for _, n := range append(nodes(base), nodes(got)...) {
		if n.id != "" && got.FileOf(n.id) != stands[n.id] {
			t.Fatalf("node %s stands in %q, the index says %q", n.id, stands[n.id], got.FileOf(n.id))
		}
	}
}

// equal compares two projects.
func equal(t *testing.T, got, want *ops.Project, changes []ops.Change) {
	t.Helper()
	written, removed, err := got.Changed(want)
	if err != nil {
		t.Fatal(err)
	}
	for path, data := range written {
		wantData := []byte("(no document)")
		if d := want.Document(path); d != nil {
			wantData, _ = jcs.Marshal(d.Tree)
		}
		t.Fatalf("%s:\n got %s\nwant %s\nchanges:\n%s", path, data, wantData, summary(changes))
	}
	if len(removed) > 0 {
		t.Fatalf("missing %v\nchanges:\n%s", removed, summary(changes))
	}
}

// summary lists changes, one a line.
func summary(changes []ops.Change) string {
	var b strings.Builder
	for _, c := range changes {
		fmt.Fprintf(&b, "%d g%d %s %s %s node=%s slot=%s index=%d path=%s name=%s %v\n",
			c.ID, c.Group, c.Op, c.File, c.Target, c.Node, c.Slot, c.Index, c.Path, c.Name, c.Security)
	}
	return b.String()
}

// projects lists the sample projects.
func projects(t *testing.T) []string {
	t.Helper()
	entries, err := os.ReadDir(samples)
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	for _, e := range entries {
		if _, err := os.Stat(filepath.Join(samples, e.Name(), "app.json")); err == nil {
			out = append(out, e.Name())
		}
	}
	if len(out) < 3 {
		t.Fatalf("only %v found", out)
	}
	return out
}

// Verifies: AI-002, AI-004.
//
// What the model reads can be written back: every document of every sample
// project survives the way through aliases unchanged.
func TestShownDocumentsReadBackUnchanged_AI_004(t *testing.T) {
	for _, name := range projects(t) {
		t.Run(name, func(t *testing.T) {
			f := load(t, name)
			for _, path := range f.base.Paths() {
				d := f.base.Document(path)
				shown := f.aliases.Show(d.Place.Kind, d.Tree)
				text, err := jcs.Marshal(shown)
				if err != nil {
					t.Fatal(err)
				}
				if id := uuidIn(text); id != "" {
					t.Errorf("%s: the model sees the identifier %s", path, id)
				}
				got, err := f.editor.Adopt(d.Place.Kind, shown)
				if err != nil {
					t.Fatalf("%s: %v", path, err)
				}
				want := map[string]any{}
				for k, v := range d.Tree {
					if k != "$schema" && k != "schemaVersion" {
						want[k] = v
					}
				}
				same(t, path, got, want)
			}
		})
	}
}

// same compares two JSON trees by their canonical bytes.
func same(t *testing.T, what string, got, want any) {
	t.Helper()
	g, err1 := jcs.Marshal(got)
	w, err2 := jcs.Marshal(want)
	if err1 != nil || err2 != nil || string(g) != string(w) {
		t.Errorf("%s:\n got %s %v\nwant %s %v", what, g, err1, w, err2)
	}
}

// uuidIn returns the first identifier in a text.
func uuidIn(text []byte) string {
	for i := 0; i+36 <= len(text); i++ {
		if s := string(text[i : i+36]); validID(s) {
			return s
		}
	}
	return ""
}

// node is a node of a project with its document.
type node struct {
	id   string
	file string
	obj  map[string]any
}

// nodes lists the nodes of all documents.
func nodes(p *ops.Project) []node {
	var out []node
	for _, path := range p.Paths() {
		var visit func(obj map[string]any)
		visit = func(obj map[string]any) {
			id, _ := obj["id"].(string)
			out = append(out, node{id: id, file: path, obj: obj})
			children, _ := obj["children"].([]any)
			for _, c := range children {
				if m, ok := c.(map[string]any); ok {
					visit(m)
				}
			}
			slots, _ := obj["slots"].(map[string]any)
			for _, name := range slices.Sorted(keys(slots)) {
				switch fill := slots[name].(type) {
				case map[string]any:
					visit(fill)
				case []any:
					for _, c := range fill {
						if m, ok := c.(map[string]any); ok {
							visit(m)
						}
					}
				}
			}
		}
		if root, ok := p.Document(path).Tree["root"].(map[string]any); ok {
			visit(root)
		}
	}
	return out
}

// keys iterates over the keys of a map.
func keys(m map[string]any) func(func(string) bool) {
	return func(yield func(string) bool) {
		for k := range m {
			if !yield(k) {
				return
			}
		}
	}
}

// place picks a parent in a document that takes nodes, with a slot.
func place(r *rand.Rand, all []node, file string) (parent node, slot string, ok bool) {
	for range 50 {
		n := all[r.IntN(len(all))]
		typ, _ := n.obj["type"].(string)
		w, known := registry.LookupWidget(typ)
		if !known || (file != "" && n.file != file) {
			continue
		}
		if w.Children != nil {
			return n, "", true
		}
		if len(w.Slots) > 0 {
			return n, w.Slots[r.IntN(len(w.Slots))].Name, true
		}
	}
	return node{}, "", false
}

// randomOperation makes up an operation on the project as it is now.
func randomOperation(r *rand.Rand, f *fixture, step int) map[string]any {
	all := nodes(f.editor.Project())
	n := all[r.IntN(len(all))]
	target := f.aliases.Alias("n", n.id)
	index := json.Number(strconv.Itoa(r.IntN(4)))
	fresh := func(suffix string) map[string]any {
		return map[string]any{"type": "Text", "id": fmt.Sprintf("@s%d%s", step, suffix), "props": map[string]any{"text": suffix}}
	}
	property := "/props/p" + strconv.Itoa(r.IntN(2))
	entry := "entry" + strconv.Itoa(r.IntN(3))
	page := f.aliases.Alias("n", f.editor.Project().Document(n.file).ID())
	switch r.IntN(12) {
	case 0, 1:
		if parent, slot, ok := place(r, all, ""); ok {
			box := map[string]any{"type": "Column", "children": []any{fresh("a"), fresh("b")}}
			return map[string]any{"op": "insertNode", "parent": f.aliases.Alias("n", parent.id), "slot": slot, "index": index, "node": box}
		}
	case 2, 3, 4, 5:
		if parent, slot, ok := place(r, all, n.file); ok {
			return map[string]any{"op": "moveNode", "target": target, "parent": f.aliases.Alias("n", parent.id), "slot": slot, "index": index}
		}
	case 6:
		return map[string]any{"op": "setValue", "target": target, "path": property, "value": json.Number(strconv.Itoa(r.IntN(3)))}
	case 7:
		if props, _ := n.obj["props"].(map[string]any); len(props) > 0 {
			names := slices.Sorted(keys(props))
			return map[string]any{"op": "unsetValue", "target": target, "path": "/props/" + names[r.IntN(len(names))]}
		}
	case 8:
		// Wrap: a new node holds the old one, which is said again whole.
		children := []any{f.aliases.ShowNode(n.obj), fresh("w")}
		return map[string]any{"op": "replaceNode", "target": target, "node": map[string]any{"type": "Column", "children": children}}
	case 9:
		if state, _ := f.editor.Project().Document(n.file).Tree["state"].([]any); len(state) > 0 {
			old, _ := state[r.IntN(len(state))].(map[string]any)
			return map[string]any{"op": "removeEntry", "target": page, "list": "state", "name": old["name"]}
		}
	case 10:
		return map[string]any{
			"op": "upsertEntry", "target": page, "list": "state", "index": index,
			"entry": map[string]any{"name": entry, "type": "int", "default": json.Number(strconv.Itoa(r.IntN(5)))},
		}
	}
	return map[string]any{"op": "deleteNode", "target": target}
}

// Verifies: AI-005.
//
// Random edits of real projects: accepting every change gives exactly the
// edited project, and accepting some of the groups never fails halfway.
func TestAcceptingAllChangesGivesTheResult_AI_005(t *testing.T) {
	var applied sync.Map
	t.Cleanup(func() {
		for _, op := range []string{"insertNode", "replaceNode", "moveNode", "setValue", "unsetValue", "deleteNode", "upsertEntry", "removeEntry"} {
			if _, ok := applied.Load(op); !ok {
				t.Errorf("no %s was applied", op)
			}
		}
	})
	for _, name := range projects(t) {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			for seed := range uint64(40) {
				r := rand.New(rand.NewPCG(seed, 12)) //nolint:gosec // G404: reproducible test data, not security.
				f := load(t, name)
				if len(nodes(f.base)) == 0 {
					t.Skip("no node trees")
				}
				for step := range 1 + r.IntN(12) {
					op := randomOperation(r, f, step)
					problems, err := f.editor.Apply([]any{op})
					if err != nil {
						t.Fatal(err)
					}
					if len(problems) == 0 {
						applied.Store(op["op"], true)
					}
				}
				changes := f.diff(t)
				some := map[int]bool{}
				for _, c := range changes {
					if _, drawn := some[c.Group]; !drawn {
						some[c.Group] = r.IntN(2) == 0
					}
				}
				accepted, _ := ops.Accept(f.base, changes, func(c ops.Change) bool { return some[c.Group] })
				unique(t, accepted)
			}
		})
	}
}

// unique checks that no node stands in a project twice.
func unique(t *testing.T, p *ops.Project) {
	t.Helper()
	seen := map[string]bool{}
	for _, n := range nodes(p) {
		if seen[n.id] {
			t.Fatalf("%s: the node %s is there twice", n.file, n.id)
		}
		seen[n.id] = true
	}
}

// Verifies: AI-005.
func TestDiffOfTheSameProjectIsEmpty_AI_005(t *testing.T) {
	for _, name := range projects(t) {
		f := load(t, name)
		if changes := ops.Diff(f.base, f.base.Clone()); len(changes) > 0 {
			t.Errorf("%s: %s", name, summary(changes))
		}
	}
}

// Verifies: AI-002.
//
// The schema that a provider enforces and the parser agree on every
// operation and its fields.
func TestOperationSchemaMatchesTheParser_AI_002(t *testing.T) {
	data, err := os.ReadFile("../../../../schema/ai/operations.schema.json")
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Defs map[string]struct {
			Required   []string `json:"required"`
			Properties map[string]struct {
				Const string `json:"const"`
			} `json:"properties"`
		} `json:"$defs"`
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	got := map[string][2][]string{}
	for _, def := range doc.Defs {
		name := def.Properties["op"].Const
		if name == "" {
			continue
		}
		var required, optional []string
		for field := range def.Properties {
			switch {
			case field == "op":
			case slices.Contains(def.Required, field):
				required = append(required, field)
			default:
				optional = append(optional, field)
			}
		}
		slices.Sort(required)
		slices.Sort(optional)
		got[name] = [2][]string{required, optional}
	}
	want := ops.Signatures()
	for name, sig := range want {
		slices.Sort(sig[0])
		slices.Sort(sig[1])
		if !reflect.DeepEqual(got[name], sig) {
			t.Errorf("%s: schema %v, parser %v", name, got[name], sig)
		}
	}
	if len(got) != len(want) {
		t.Errorf("the schema has %d operations, the parser %d", len(got), len(want))
	}
}

// validID reports whether a text is an identifier.
func validID(s string) bool {
	_, err := uuid7.Parse(s)
	return err == nil
}

// Verifies: AI-006.
// Touched names each document an operation changed, once and only since it
// was asked last, so that a watcher is sent what is new.
func TestTouchedNamesWhatChangedSinceTheLastTime_AI_006(t *testing.T) {
	t.Parallel()
	f := load(t, "starter")
	if got := f.editor.Touched(); len(got) != 0 {
		t.Errorf("before any operation: %q", got)
	}
	page := func(key string) string {
		return `{"op":"createDocument","plugin":"welcome","document":{"kind":"page","key":"` + key + `","route":"` + key + `","pageKind":"screen","title":"New","root":{"type":"Column"}}}`
	}
	if problems := f.apply(t, `[`+page("two")+`,`+page("one")+`]`); len(problems) != 0 {
		t.Fatalf("problems: %v", problems)
	}
	got := f.editor.Touched()
	for _, want := range []string{"plugins/welcome/pages/one.page.json", "plugins/welcome/pages/two.page.json"} {
		if !slices.Contains(got, want) {
			t.Errorf("changed %q, without %s", got, want)
		}
	}
	if !slices.IsSorted(got) || len(slices.Compact(slices.Clone(got))) != len(got) {
		t.Errorf("changed %q, want each once and in order", got)
	}
	if problems := f.apply(t, `[{"op":"deleteNode","node":"nobody"}]`); len(problems) != 1 {
		t.Fatalf("an operation on nothing: %v", problems)
	}
	if got := f.editor.Touched(); len(got) != 0 {
		t.Errorf("after an operation that failed: %q", got)
	}
}
