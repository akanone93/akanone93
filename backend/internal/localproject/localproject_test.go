// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package localproject

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

var documents = filepath.Join("..", "..", "..", "schema", "testdata", "documents")

// Verifies: CLI-005.
// A project with functions compiles from its build output alone.
func TestCompile_CLI_005(t *testing.T) {
	t.Parallel()
	for _, dev := range []bool{false, true} {
		res, err := Compile(filepath.Join(documents, "plux_express"), dev, nil)
		if err != nil || res.Diagnostics.HasErrors() || res.App == nil {
			t.Fatalf("dev %t: %v %v", dev, err, res)
		}
		var out, errOut strings.Builder
		if code := Print(res.Diagnostics, []Bundle{{File: "app.pxb", Hash: "abc", Size: 3}}, false, &out, &errOut); code != cliio.ExitOK || out.String() != "abc  app.pxb (3 bytes)\n" || !strings.Contains(errOut.String(), "0 errors") {
			t.Errorf("%d %q %q", code, out.String(), errOut.String())
		}
	}
}

// Verifies: CLI-005.
// A project that does not compile says what is wrong, as text and as JSON.
func TestPrint_CLI_005(t *testing.T) {
	t.Parallel()
	res, err := Compile(t.TempDir(), false, nil)
	if err != nil {
		t.Fatal(err)
	}
	var out, errOut strings.Builder
	if code := Print(res.Diagnostics, nil, true, &out, &errOut); code != cliio.ExitFailed || !strings.Contains(out.String(), `"ok": false`) {
		t.Errorf("%d %q", code, out.String())
	}
	if code := Print(res.Diagnostics, nil, false, &out, &errOut); code != cliio.ExitFailed || !strings.Contains(errOut.String(), "PLX-") {
		t.Errorf("%d %q", code, errOut.String())
	}
}

// Verifies: CLI-005.
// Every function without build output is named.
func TestLoad_CLI_005(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	for _, name := range []string{"a.one", "a.two"} {
		if err := os.MkdirAll(filepath.Join(dir, "functions", name), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := cliio.WriteFile(filepath.Join(dir, "functions", name, "function.json"), []byte(`{"name":"`+name+`","placement":"server"}`)); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := Load(dir); err == nil || !strings.Contains(err.Error(), "a.one") || !strings.Contains(err.Error(), "a.two") {
		t.Errorf("%v", err)
	}
	cat, err := Load(filepath.Join(documents, "plux_bank"))
	if err != nil || !cat.DeviceFunctionsEnabled() {
		t.Fatal(err)
	}
	if _, ok := cat.Function("nobody.wrote", ""); ok {
		t.Error("an unknown function is found")
	}
	if got := DiagnosticsLine([]*pluxv1.Diagnostic{{Code: "PLX-1", Message: "a"}, {Code: "PLX-2", Message: "b"}}); got != " PLX-1: a; PLX-2: b" {
		t.Errorf("%q", got)
	}
}
