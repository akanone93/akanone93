// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// fakeDriver is a small app: a menu, a PIN and an end.
type fakeDriver struct {
	secret bool
	events []adapter.EventKind
	typed  []string
}

func (d *fakeDriver) HandleUSSD(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	d.events = append(d.events, e.Kind)
	d.typed = append(d.typed, e.Text)
	d.secret = e.Text == "1"
	switch {
	case e.Kind == adapter.EventBegin:
		return adapter.Reply{Text: "1 Balance"}, nil
	case e.Text == "1":
		return adapter.Reply{Text: "Enter PIN"}, nil
	}
	return adapter.Reply{Text: "10 ETB", End: true}, nil
}

func (*fakeDriver) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

func (d *fakeDriver) Secret() bool { return d.secret }

func (*fakeDriver) Problems() []string { return nil }

// projectDir is a project that is not on USSD.
var projectDir = filepath.Join("..", "..", "..", "schema", "testdata", "documents", "loan-calculator")

// writeTemp writes a file the test hands to the command.
func writeTemp(t *testing.T, name, body string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func simulate(driver *fakeDriver, stdin string, args ...string) (int, string, string) {
	var out, errOut strings.Builder
	c := newTool(strings.NewReader(stdin), &out, &errOut)
	if driver != nil {
		c.simulator = func(simulator.Project) (simulator.Driver, error) { return driver, nil }
	}
	code := c.run(append([]string{"simulate", "-C", projectDir}, args...))
	return code, out.String(), errOut.String()
}

// Verifies: CLI-009.
// A script drives the session and checks each screen; a differing screen
// fails with PLX-9502, and the reply to a secret prompt is never printed.
func TestUssdSimulateScript_CLI_009(t *testing.T) {
	t.Parallel()
	script := writeTemp(t, "s.json", `{"dial":"*847#","expect":"1 Balance","steps":[{"reply":"1","expect":"Enter PIN"},{"reply":"4321","expect":"10 ETB"}]}`)
	d := &fakeDriver{}
	code, out, errOut := simulate(d, "", "--script", script)
	if code != cliio.ExitOK || !strings.Contains(out, "> ****\n10 ETB\n(the session ended)") || strings.Contains(out+errOut, "4321") {
		t.Errorf("%d %q %q", code, out, errOut)
	}
	if len(d.typed) != 3 || d.typed[2] != "4321" {
		t.Errorf("events: %d", len(d.typed))
	}
	code, out, _ = simulate(&fakeDriver{}, "", "--script", script, "--json")
	if code != cliio.ExitOK || !strings.Contains(out, `"ok": true`) || strings.Contains(out, "4321") {
		t.Errorf("json: %d %q", code, out)
	}
	for name, body := range map[string]string{
		"differs":    `{"dial":"*847#","steps":[{"reply":"1","expect":"other"}]}`,
		"steps left": `{"dial":"*847#","steps":[{"reply":"2"},{"reply":"3"}]}`,
	} {
		code, out, errOut = simulate(&fakeDriver{}, "", "--script", writeTemp(t, "f.json", body), "--json")
		if code != cliio.ExitFailed || !strings.Contains(out, `"ok": false`) || !strings.Contains(errOut, "PLX-9502") {
			t.Errorf("%s: %d %q %q", name, code, out, errOut)
		}
	}
}

// Verifies: CLI-009.
// Without a script a person dials and replies; the end of input hangs up.
func TestUssdSimulateInteractive_CLI_009(t *testing.T) {
	t.Parallel()
	code, out, errOut := simulate(&fakeDriver{}, "*847#\n1\n4321\n")
	if code != cliio.ExitOK || !strings.Contains(out, "10 ETB") || strings.Contains(out+errOut, "4321") {
		t.Errorf("%d %q %q", code, out, errOut)
	}
	d := &fakeDriver{}
	if code, _, _ := simulate(d, "", "--dial", "*847#"); code != cliio.ExitOK || len(d.events) != 2 || d.events[1] != adapter.EventEnd {
		t.Errorf("hang up: %d %v", code, d.events)
	}
}

// Verifies: CLI-009.
// An unknown profile is PLX-9500, and an app that is not on USSD is refused.
func TestUssdSimulateRefused_CLI_009(t *testing.T) {
	t.Parallel()
	if code, _, errOut := simulate(&fakeDriver{}, "", "--profile", "nope"); code != cliio.ExitFailed || !strings.Contains(errOut, "PLX-9500") {
		t.Errorf("profile: %d %q", code, errOut)
	}
	if code, _, errOut := simulate(nil, "", "--dial", "*847#"); code != cliio.ExitFailed || !strings.Contains(errOut, "PLX-4502") {
		t.Errorf("not on USSD: %d %q", code, errOut)
	}
	if code, _, _ := simulate(&fakeDriver{}, "", "--script", writeTemp(t, "b.json", `{"steps":[]}`)); code != cliio.ExitUsage {
		t.Errorf("bad script: %d", code)
	}
}

// Verifies: CLI-009, USSD-039.
// The command plays a local project without a server: the home menu, the
// page with its design-time data, and the PIN, which is masked. An element
// that USSD cannot run does not stop it.
func TestUssdSimulatePlaysAProject_CLI_009(t *testing.T) {
	t.Parallel()
	bank := filepath.Join("..", "..", "internal", "ussd", "simulator", "testdata", "bank")
	var out, errOut strings.Builder
	c := newTool(strings.NewReader("1\n1\n250\nS3CRETWORD\n4711\n00\n4\n"), &out, &errOut)
	if code := c.run([]string{"simulate", "-C", bank, "--locale", "en", "--dial", "*847#"}); code != cliio.ExitOK {
		t.Fatalf("%d %q", code, errOut.String())
	}
	for _, want := range []string{"Abay Bank", "My money", "You have Birr 100", "Amount", "can be seen", "> ****", "It was sent"} {
		if !strings.Contains(out.String(), want) {
			t.Errorf("%q is not in\n%s", want, out.String())
		}
	}
	if all := out.String() + errOut.String(); strings.Contains(all, "4711") || strings.Contains(all, "S3CRETWORD") {
		t.Error("a secret was printed")
	}
}
