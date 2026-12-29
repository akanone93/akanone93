// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
)

// sensitiveTypeFields lists the fields of the bundle's declared types that
// carry the tag, as `Type.field`.
func sensitiveTypeFields(t *testing.T, b *bundle.Bundle) []string {
	t.Helper()
	strs := stringsOf(t, b)
	var out []string
	for i := range b.Sections {
		if b.Sections[i].Kind != bundle.SectionSchemas {
			continue
		}
		sch := fbs.GetRootAsSchemas(b.Sections[i].Data, 0)
		var decl fbs.TypeDecl
		var field fbs.Param
		for j := range sch.TypesLength() {
			sch.Types(&decl, j)
			for k := range decl.FieldsLength() {
				if decl.Fields(&field, k); field.Sensitive() {
					out = append(out, strs(decl.Name())+"."+strs(field.Name()))
				}
			}
		}
	}
	return out
}

// TestSensitiveFieldsOfTypes checks that a field tagged sensitive in a type
// of the app or of a plugin is tagged in its bundle too. A runtime that does
// not know the tag keeps the value in plain text, such as in the snapshot of
// a text session.
// Verifies: SCH-012, CHN-012.
func TestSensitiveFieldsOfTypes_SCH_012(t *testing.T) {
	t.Parallel()
	m := project(t, dataDir)
	declare := func(name string) func(doc map[string]any) {
		return func(doc map[string]any) {
			types, _ := doc["types"].([]any)
			doc["types"] = append(types, map[string]any{"name": name, "fields": []any{
				map[string]any{"name": "holder", "type": "string"},
				map[string]any{"name": "account", "type": "string", "sensitive": true},
				map[string]any{"name": "branch", "type": "string", "sensitive": false},
			}})
		}
	}
	edit(t, m, "app.json", declare("Wallet"))
	edit(t, m, "plugins/shop/plugin.json", declare("Card"))
	res := Compile(m, DefaultOptions())
	if res.App == nil {
		t.Fatalf("the project does not compile: %v", res.Diagnostics)
	}
	for i, want := range []string{"Wallet.account", "Card.account"} {
		if got := sensitiveTypeFields(t, readAll(t, res)[i]); !slices.Equal(got, []string{want}) {
			t.Errorf("bundle %d tags %v, want only %s", i, got, want)
		}
	}
}
