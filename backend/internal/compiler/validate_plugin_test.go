// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// studioSources are the documents Studio's data source designer writes when
// its form is filled in for each kind of source: the designer's own tests
// assert that filling the form gives exactly these
// (studio/apps/web/src/features/designers/source-form.test.tsx).
var studioSources = filepath.Join("testdata", "studio_sources.json")

// studioProject is the data conformance project with the plugin declaring
// what the designer wrote.
func studioProject(t *testing.T) fstest.MapFS {
	t.Helper()
	raw, err := os.ReadFile(studioSources)
	if err != nil {
		t.Fatal(err)
	}
	var written map[string]any
	if err := json.Unmarshal(raw, &written); err != nil {
		t.Fatal(err)
	}
	m := project(t, dataDir)
	for _, g := range written["actionGraphs"].([]any) {
		graph, err := json.Marshal(g)
		if err != nil {
			t.Fatal(err)
		}
		m["plugins/shop/actions/"+g.(map[string]any)["key"].(string)+".graph.json"] = &fstest.MapFile{Data: graph}
	}
	edit(t, m, shopFile, func(doc map[string]any) {
		for _, k := range []string{"collections", "dataSources", "triggers"} {
			doc[k] = written[k]
		}
	})
	return m
}

// problemAt reports whether diags hold the code at the pointer.
func problemAt(diags plxerr.Diagnostics, code plxerr.Code, ptr string) bool {
	return slices.ContainsFunc(diags, func(d plxerr.Diagnostic) bool { return d.Code == code && d.Path == ptr })
}

// TestStudioSourceForms checks what the data source designer writes with
// the compiler: a source of every kind it has a form for compiles.
// Verifies: STU-063, DAT-001, DAT-004, DAT-010, DAT-011, DAT-012, DAT-020, DAT-031, DAT-080, DB-006.
func TestStudioSourceForms(t *testing.T) {
	t.Parallel()
	m := studioProject(t)
	v, _ := NewValidator(m, DefaultOptions())
	if v == nil {
		t.Fatal("the project does not load")
	}
	if diags := v.ValidatePlugin(shopFile, m[shopFile].Data, nil); diags.HasErrors() {
		t.Errorf("the designer's sources have problems:\n%s", list(diags))
	}
	// The project's page reads sources the designer's do not replace.
	for _, d := range Compile(m, DefaultOptions()).Diagnostics {
		if d.File == shopFile && d.Severity == plxerr.SeverityError {
			t.Errorf("compiling the designer's sources: %v", d)
		}
	}
}

// TestValidatePlugin checks an edited manifest against the project, as the
// data source designer asks for: the problems of a source's configuration
// are located at the property that has them, where checking the document's
// shape alone finds none.
// Verifies: STU-063, DAT-001, DAT-003.
func TestValidatePlugin(t *testing.T) {
	t.Parallel()
	m := project(t, dataDir)
	v := newValidatorOf(t, m)
	if diags := v.ValidatePlugin(shopFile, m[shopFile].Data, nil); diags.HasErrors() {
		t.Fatalf("the manifest as it is:\n%s", list(diags))
	}
	broken := project(t, dataDir)
	edit(t, broken, shopFile, func(doc map[string]any) {
		cfg := at(t, doc, "dataSources/0/config")
		cfg["headers"] = map[string]any{"Authorization": "x"}
		cfg["baseUrl"] = "newUrl"
		cfg["path"] = "tasks"
	})
	data := broken[shopFile].Data
	if diags := v.ValidateDocument(shopFile, data); diags.HasErrors() {
		t.Fatalf("the shape of the manifest is right:\n%s", list(diags))
	}
	diags := v.ValidatePlugin(shopFile, data, nil)
	for _, want := range []struct {
		code plxerr.Code
		ptr  string
	}{
		{plxerr.DataSourceSecretHeader, "/dataSources/0/config/headers/Authorization"},
		{plxerr.DataSourceConfigInvalid, "/dataSources/0/config/baseUrl"},
		{plxerr.DataSourceConfigInvalid, "/dataSources/0/config/path"},
	} {
		if !problemAt(diags, want.code, want.ptr) {
			t.Errorf("no %s at %s in:\n%s", want.code, want.ptr, list(diags))
		}
	}

	// The draft of the app document that declares the variable goes with it.
	edit(t, broken, "app.json", func(doc map[string]any) {
		doc["variables"] = append(doc["variables"].([]any), map[string]any{"name": "newUrl", "type": "string"})
		for _, e := range doc["environments"].([]any) {
			e.(map[string]any)["values"].(map[string]any)["newUrl"] = "https://api.example.com"
		}
	})
	if diags := v.ValidatePlugin(shopFile, data, broken["app.json"].Data); problemAt(diags, plxerr.DataSourceConfigInvalid, "/dataSources/0/config/baseUrl") {
		t.Errorf("the draft's variable is not read:\n%s", list(diags))
	}
	if diags := v.ValidatePlugin(shopFile, data, []byte("{}")); !diags.HasErrors() {
		t.Error("a broken app document passes")
	}
	if diags := v.ValidatePlugin("plugins/none/plugin.json", m[shopFile].Data, nil); !hasLayoutFinding(diags) {
		t.Errorf("a manifest of no plugin: %v", diags)
	}
	if diags := v.ValidatePlugin(shopFile, []byte("{"), nil); !diags.HasErrors() {
		t.Error("text that is not JSON passes")
	}
}

// TestPXLSitesOfPlugin reads the scope of a plugin source's parameter and
// transform, which the designer's expression fields complete against.
// Verifies: PXL-007, DAT-004.
func TestPXLSitesOfPlugin(t *testing.T) {
	t.Parallel()
	m := project(t, dataDir)
	v := newValidatorOf(t, m)
	edit(t, m, shopFile, func(doc map[string]any) {
		at(t, doc, "dataSources/0/config")["params"] = map[string]any{"filter": map[string]any{"$expr": "null"}}
	})
	sites, envs := v.PXLSites(shopFile, m[shopFile].Data)
	for ptr, root := range map[string]string{
		"/dataSources/0/config/params/filter": "env",
		"/dataSources/1/config/transform":     "response",
	} {
		i := slices.IndexFunc(sites, func(s PXLSite) bool { return s.Pointer == ptr })
		if i < 0 {
			t.Errorf("no site at %s in %v", ptr, sites)
			continue
		}
		if _, ok := envs[sites[i].Env].Roots[root]; !ok {
			t.Errorf("%s does not read %s: %v", ptr, root, envs[sites[i].Env].Roots)
		}
	}
}

// newValidatorOf loads a project whose only diagnostics are not errors.
func newValidatorOf(t *testing.T, m fstest.MapFS) *Validator {
	t.Helper()
	v, diags := NewValidator(m, DefaultOptions())
	if v == nil || diags.HasErrors() {
		t.Fatalf("validator: %v", diags)
	}
	return v
}
