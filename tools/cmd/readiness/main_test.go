// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// repository writes a plan with one task and one requirement.
func repository(t *testing.T, rows string) string {
	t.Helper()
	root := t.TempDir()
	for name, text := range map[string]string{
		"docs/requirements.md": "| `QA-001` | P0 | MUST | Tested. | SPEC |\n",
		"docs/plans/readiness/README.md": "| Role | Holds | Works on | Must never |\n|---|---|---|---|\n| `LEAD` | me | plan | – |\n\n" +
			"| ID | Task | Owner | After | Size | State | Rows |\n|---|---|---|---|---|---|---|\n" +
			"| BAS-01 | Save | LEAD | — | S | open | " + rows + " |\n\n### BAS-01 — Save\n### `LEAD`\n**Order:** BAS-01\n",
	} {
		path := filepath.Join(root, filepath.FromSlash(name))
		if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	return root
}

func TestRun(t *testing.T) {
	t.Parallel()
	good, bad := repository(t, "QA-001"), repository(t, "—")
	cases := map[string]struct {
		args []string
		code int
		want string
	}{
		"clean plan":      {[]string{"-root", good}, exitOK, "LEAD        BAS-01"},
		"one role":        {[]string{"-root", good, "-owner", "LEAD"}, exitOK, "start  BAS-01 S  Save"},
		"row without one": {[]string{"-root", bad}, exitFindings, "QA-001 is SPEC and belongs to no task"},
		"unknown role":    {[]string{"-root", good, "-owner", "X"}, exitError, "is no role of the plan"},
		"no repository":   {[]string{"-root", filepath.Join(good, "none")}, exitError, "open the specification"},
		"unknown flag":    {[]string{"-x"}, exitError, "flag provided but not defined"},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			var out, errs bytes.Buffer
			if code := run(c.args, &out, &errs); code != c.code {
				t.Fatalf("code = %d, want %d: %s", code, c.code, errs.String())
			}
			if !strings.Contains(out.String()+errs.String(), c.want) {
				t.Fatalf("output lacks %q:\n%s%s", c.want, out.String(), errs.String())
			}
		})
	}
}
