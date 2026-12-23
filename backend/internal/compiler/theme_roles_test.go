// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"os"
	"regexp"
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// A theme that sets only color.primary has every Material role on the
// device, so a prop may name one (docs/reference/theming.md §2); a path that
// is neither a role nor a token of the theme is still refused.
//
// Verifies: THM-001, SCH-011.
func TestRoleTokensWithoutAThemeToken_THM_001(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name, style string
		code        plxerr.Code
	}{
		{"a colour role", `{"color": {"$token": "color.onSurfaceVariant"}}`, 0},
		{"a type-scale role", `{"$token": "typography.headlineSmall"}`, 0},
		{"a colour no theme has", `{"color": {"$token": "color.brandAccent"}}`, plxerr.UnresolvedReference},
		{"a style no theme has", `{"$token": "typography.hero"}`, plxerr.UnresolvedReference},
		{"a colour role where a style belongs", `{"$token": "color.onSurfaceVariant"}`, plxerr.PropTypeMismatch},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			res := compileFS(a11yProject(t, "standard", "#111111", "#EEEEEE", "["+text(tc.style, "")+"]"))
			var got []plxerr.Code
			for _, d := range res.Diagnostics {
				if d.Severity == plxerr.SeverityError && mine(d.File, d.Path) {
					got = append(got, d.Code)
				}
			}
			var want []plxerr.Code
			if tc.code != 0 {
				want = []plxerr.Code{tc.code}
			}
			if !slices.Equal(got, want) {
				t.Errorf("errors %v, want %v: %v", got, want, res.Diagnostics)
			}
		})
	}
}

// The compiler accepts exactly the roles the runtime maps.
//
// Verifies: THM-001.
func TestThemeRolesMatchTheRuntime_THM_001(t *testing.T) {
	t.Parallel()
	src, err := os.ReadFile("../../../packages/plux_flutter/lib/src/render/theme.dart")
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		list string
		got  map[string]bool
	}{{"colorRoles", colourRoles}, {"textRoles", textRoles}} {
		body := regexp.MustCompile(`(?s)const ` + tc.list + ` = <String>\[(.*?)\];`).FindSubmatch(src)
		if body == nil {
			t.Fatalf("no list %s in the runtime", tc.list)
		}
		n := 0
		for _, m := range regexp.MustCompile(`'(\w+)'`).FindAllSubmatch(body[1], -1) {
			n++
			if !tc.got[string(m[1])] {
				t.Errorf("%s: the compiler does not know %s", tc.list, m[1])
			}
		}
		if n != len(tc.got) {
			t.Errorf("%s: the runtime has %d roles, the compiler %d", tc.list, n, len(tc.got))
		}
	}
}
