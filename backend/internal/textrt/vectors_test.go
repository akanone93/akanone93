// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/json"
	"flag"
	"maps"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

var updateVectors = flag.Bool("update-vectors", false, "write the compiled bundles of the action vectors")

const vectorDir = "../../../schema/testdata/actions"

// The format of a vector file, described in schema/testdata/actions/README.md.
type vectorFile struct {
	Project map[string]json.RawMessage `json:"project"`
	Bundle  *vectorBundles             `json:"bundle,omitempty"`
	Vectors []actionVector             `json:"vectors"`
}

type vectorBundles struct {
	App     vectorBundle   `json:"app"`
	Plugins []vectorBundle `json:"plugins"`
}

type vectorBundle struct {
	Key  string `json:"key,omitempty"`
	Hash []byte `json:"hash"`
	Data string `json:"data"`
}

type actionVector struct {
	ID          string   `json:"id"`
	Requirement []string `json:"requirement"`
	// Channel is "text" for behaviour only a text channel has; the Dart
	// runner leaves those out.
	Channel string `json:"channel,omitempty"`
	// Engine is "server" for what the Dart runner cannot drive.
	Engine string `json:"engine,omitempty"`
	Start  struct {
		Page   string         `json:"page"`
		Params map[string]any `json:"params,omitempty"`
	} `json:"start"`
	Script map[string][]vectorAnswer `json:"script,omitempty"`
	Events []vectorEvent             `json:"events"`
	Expect vectorExpect              `json:"expect"`
}

type vectorAnswer struct {
	Output  any          `json:"output,omitempty"`
	Error   *vectorError `json:"error,omitempty"`
	DelayMs int64        `json:"delayMs,omitempty"`
}

type vectorError struct {
	Kind string `json:"kind"`
	Code string `json:"code"`
}

type vectorEvent struct {
	Fire    string `json:"fire,omitempty"`
	Back    bool   `json:"back,omitempty"`
	AfterMs int64  `json:"afterMs,omitempty"`
}

type vectorStep struct {
	Step    string `json:"step"`
	Attempt int    `json:"attempt"`
	Outcome string `json:"outcome"`
	// Redacted names the inputs the trace does not keep, sorted.
	Redacted []string `json:"redacted,omitempty"`
}

type vectorExpect struct {
	Trace      []vectorStep              `json:"trace"`
	State      map[string]map[string]any `json:"state"`
	Navigation []string                  `json:"navigation"`
	Errors     []vectorError             `json:"errors,omitempty"`
	Problems   []string                  `json:"problems,omitempty"`
}

func decodeStrict(t testing.TB, data []byte, into any) {
	t.Helper()
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	dec.UseNumber()
	if err := dec.Decode(into); err != nil {
		t.Fatal(err)
	}
}

// compileVector compiles the documents of a file into what both engines read.
func compileVector(t testing.TB, f *vectorFile) *vectorBundles {
	t.Helper()
	m := fstest.MapFS{}
	for name, doc := range f.Project {
		m[name] = &fstest.MapFile{Data: doc}
	}
	res := compiler.Compile(m, compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			t.Log(d.String())
		}
		t.Fatal("the project does not compile")
	}
	out := &vectorBundles{App: vectorBundle{Hash: res.App.Hash[:], Data: base64.StdEncoding.EncodeToString(res.App.Data)}}
	for _, p := range res.Plugins {
		out.Plugins = append(out.Plugins, vectorBundle{Key: p.Key, Hash: p.Hash[:], Data: base64.StdEncoding.EncodeToString(p.Data)})
	}
	return out
}

func (b vectorBundle) bundle(t testing.TB) Bundle {
	t.Helper()
	data, err := base64.StdEncoding.DecodeString(b.Data)
	if err != nil {
		t.Fatal(err)
	}
	out := Bundle{Key: b.Key, Data: data}
	copy(out.Hash[:], b.Hash)
	return out
}

func writeVectorFile(t testing.TB, path string, f *vectorFile) {
	t.Helper()
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(f); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, buf.Bytes(), 0o600); err != nil {
		t.Fatal(err)
	}
}

// Verifies: CHN-009.
func TestActionVectors_CHN_009(t *testing.T) {
	t.Parallel()
	paths, err := filepath.Glob(filepath.Join(vectorDir, "*.json"))
	if err != nil || len(paths) == 0 {
		t.Fatalf("no vector files: %v", err)
	}
	for _, path := range paths {
		t.Run(filepath.Base(path), func(t *testing.T) {
			t.Parallel()
			data, err := os.ReadFile(filepath.Clean(path))
			if err != nil {
				t.Fatal(err)
			}
			var f vectorFile
			decodeStrict(t, data, &f)
			want := compileVector(t, &f)
			if *updateVectors {
				f.Bundle = want
				writeVectorFile(t, path, &f)
			}
			if !reflect.DeepEqual(f.Bundle, want) {
				t.Fatal("the bundle is stale: run go test ./internal/textrt -run Vector -update-vectors")
			}
			src := Source{App: f.Bundle.App.bundle(t), Sequence: 1, Environment: "production"}
			for _, p := range f.Bundle.Plugins {
				src.Plugins = append(src.Plugins, p.bundle(t))
			}
			rel, err := openForTest(src, Options{Features: everyFeature})
			if err != nil {
				t.Fatal(err)
			}
			for _, v := range f.Vectors {
				t.Run(v.ID, func(t *testing.T) {
					t.Parallel()
					runVector(t, rel, v)
				})
			}
		})
	}
}

// pxlValue gives a JSON value of a vector as the executor holds it.
func pxlValue(v any) pxl.Value {
	switch v := v.(type) {
	case json.Number:
		if n, err := v.Int64(); err == nil {
			return n
		}
		f, _ := v.Float64()
		return f
	case []any:
		out := pxl.List{}
		for _, e := range v {
			out = append(out, pxlValue(e))
		}
		return out
	case map[string]any:
		out := pxl.Map{}
		for k, e := range v {
			out[k] = pxlValue(e)
		}
		return out
	}
	return v
}

// jsonOf writes a value so that the engine's and the vector's compare.
func asJSON(t testing.TB, v any) string {
	t.Helper()
	data, err := json.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return string(data)
}

func vectorCode(t testing.TB, code string) plxerr.Code {
	t.Helper()
	for _, c := range []plxerr.Code{
		plxerr.ActionCustomError, plxerr.ActionTimeout, plxerr.DataRequestTimeout, plxerr.ActionValueInvalid,
	} {
		if c.String() == code {
			return c
		}
	}
	t.Fatalf("unknown code %s", code)
	return 0
}

// scripted answers the steps of a vector, each answer once.
func scripted(t testing.TB, st *stage, v actionVector) map[string][]vectorAnswer {
	t.Helper()
	left := map[string][]vectorAnswer{}
	for step, answers := range v.Script {
		left[step] = slices.Clone(answers)
		st.script[step] = func(ctx context.Context, _ *actionCall) (actionResult, error) {
			if len(left[step]) == 0 {
				t.Errorf("step %s ran more often than its script answers", step)
				return actionResult{}, fail(plxerr.ActionValueInvalid, "unscripted")
			}
			a := left[step][0]
			left[step] = left[step][1:]
			// The step's bound is a deadline of the real clock and the delay
			// is of the fake one: an answer later than the bound never comes.
			delay := time.Duration(a.DelayMs) * time.Millisecond
			if deadline, ok := ctx.Deadline(); ok && delay > time.Until(deadline) {
				st.host.now = st.host.now.Add(time.Until(deadline))
				return actionResult{}, context.DeadlineExceeded
			}
			st.host.now = st.host.now.Add(delay)
			if a.Error != nil {
				kind, ok := errorKinds[a.Error.Kind]
				if !ok {
					t.Errorf("unknown kind %s", a.Error.Kind)
				}
				return actionResult{}, &runFailure{kind: kind, code: vectorCode(t, a.Error.Code), message: "scripted"}
			}
			return actionResult{output: pxlValue(a.Output)}, nil
		}
	}
	return left
}

func runVector(t *testing.T, rel *Release, v actionVector) {
	t.Helper()
	st := &stage{
		t: t, o: runnerOptions{id: "vector", values: true, random: func() float64 { return 1 }},
		host: &runHost{now: testHost{}.Now()}, data: map[string]pxl.Value{},
		script: map[string]func(context.Context, *actionCall) (actionResult, error){},
	}
	s, err := newSession(rel, st.host, sessionOptions{subject: "subject-1"})
	if err != nil {
		t.Fatal(err)
	}
	st.use(s)
	s.handlers["kvGet"] = actionHandler{run: func(ctx context.Context, c *actionCall) (actionResult, error) {
		key, _ := c.input["key"].(string)
		f := st.script[key]
		if f == nil {
			t.Errorf("no script for %s", key)
			return actionResult{}, fail(plxerr.ActionValueInvalid, "unscripted")
		}
		return f(ctx, c)
	}}
	left := scripted(t, st, v)
	var params pxl.Map
	if v.Start.Params != nil {
		params, _ = pxlValue(v.Start.Params).(pxl.Map)
	}
	if err := st.r.open(t.Context(), st.page(v.Start.Page), params, nil); err != nil {
		t.Fatal(err)
	}
	for _, e := range v.Events {
		st.host.now = st.host.now.Add(time.Duration(e.AfterMs) * time.Millisecond)
		switch {
		case e.Back:
			st.r.back(t.Context())
		default:
			st.press(e.Fire)
		}
	}
	for step, answers := range left {
		if len(answers) > 0 {
			t.Errorf("step %s left %d answers unused", step, len(answers))
		}
	}
	got := vectorExpect{Trace: []vectorStep{}, State: map[string]map[string]any{}, Navigation: []string{}}
	for _, r := range st.traces {
		for _, x := range r.Steps {
			step := vectorStep{Step: x.ID, Attempt: x.Attempts, Outcome: string(x.Status)}
			for _, name := range slices.Sorted(maps.Keys(x.Inputs)) {
				if x.Inputs[name] == Redacted {
					step.Redacted = append(step.Redacted, name)
				}
			}
			got.Trace = append(got.Trace, step)
		}
		if r.Status == TraceFailed {
			got.Errors = append(got.Errors, vectorError{Kind: r.ErrorKind, Code: r.ErrorCode})
		}
	}
	for scope, names := range v.Expect.State {
		values := scopeValues(st, scope)
		got.State[scope] = map[string]any{}
		for name := range names {
			got.State[scope][name] = values[name]
		}
	}
	for _, p := range st.s.pages {
		got.Navigation = append(got.Navigation, p.model.route)
	}
	for _, err := range st.s.takeProblems() {
		code, _ := plxerr.CodeOf(err)
		got.Problems = append(got.Problems, code.String())
	}
	want := v.Expect
	if want.State == nil {
		want.State = map[string]map[string]any{}
	}
	for _, part := range []struct {
		name      string
		got, want any
	}{
		{"trace", got.Trace, want.Trace},
		{"state", got.State, want.State},
		{"navigation", got.Navigation, want.Navigation},
		{"errors", got.Errors, want.Errors},
		{"problems", got.Problems, want.Problems},
	} {
		if g, w := asJSON(t, part.got), asJSON(t, part.want); g != w {
			t.Errorf("%s:\n got %s\nwant %s", part.name, g, w)
		}
	}
}

func scopeValues(st *stage, scope string) map[string]any {
	out := map[string]any{}
	var values pxl.Map
	switch scope {
	case "app":
		values = st.s.app.values
	case "plugin":
		for _, p := range st.s.plugins {
			values = p.values
		}
	case "page":
		values = st.s.top().state.values
	default:
		st.t.Fatalf("no scope %s", scope)
	}
	for k, v := range values {
		out[k] = v
	}
	return out
}
