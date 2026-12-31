// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Command plux-ussd plays USSD sessions and tests connections to operators for
// the plux command. It holds the parts of plux ussd that run server code, which
// is under the AGPL, so that plux itself stays under Apache-2.0 (ADR-0022).
// plux starts it; nobody has to call it by hand.
package main

import (
	"fmt"
	"io"
	"net/http"
	"os"
	"time"

	"github.com/nightCode42/plux3/backend/internal/buildinfo"
	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

const usage = "Usage: plux-ussd simulate|contract|version [flags]\n\n" +
	"The programs behind plux ussd simulate and plux ussd adapters test, which start it.\n"

// tokenEnv carries the token of the server from plux: an argument would show
// it to every user of the machine.
const tokenEnv = "PLUX_TOKEN" //nolint:gosec // G101: the name of a variable, not a token

// tool is what a command stands on; tests replace its parts.
type tool struct {
	stdin          io.Reader
	stdout, stderr io.Writer
	httpClient     *http.Client
	token          string
	// simulator makes what answers a local project.
	simulator func(simulator.Project) (simulator.Driver, error)
}

func newTool(stdin io.Reader, stdout, stderr io.Writer) tool {
	return tool{
		stdin: stdin, stdout: stdout, stderr: stderr, httpClient: &http.Client{Timeout: 5 * time.Minute}, token: os.Getenv(tokenEnv),
		simulator: func(p simulator.Project) (simulator.Driver, error) { return simulator.NewApp(p) }, //nolint:wrapcheck // the package's error
	}
}

func main() {
	os.Exit(newTool(os.Stdin, os.Stdout, os.Stderr).run(os.Args[1:]))
}

// run executes the command and returns the exit code of the process.
func (t tool) run(args []string) int {
	if len(args) > 0 {
		switch args[0] {
		case "simulate":
			return t.simulate(args[1:])
		case "contract":
			return t.contract(args[1:])
		case "version", "--version":
			_, _ = fmt.Fprintln(t.stdout, "plux-ussd", buildinfo.Get())
			return cliio.ExitOK
		case "help", "-h", "--help":
			_, _ = fmt.Fprint(t.stdout, usage)
			return cliio.ExitOK
		}
	}
	_, _ = fmt.Fprint(t.stderr, usage)
	return cliio.ExitUsage
}

// fail reports an error under the name the person called and returns its exit
// code.
func (t tool) fail(cmd string, err error) int {
	_, _ = fmt.Fprintf(t.stderr, "plux %s: %v\n", cmd, err)
	return cliio.ExitCode(err)
}

// emit prints v as JSON with --json, else the text.
func (t tool) emit(jsonOut bool, v any, text string) int {
	if !jsonOut {
		_, _ = fmt.Fprint(t.stdout, text)
		return cliio.ExitOK
	}
	if err := cliio.PrintJSON(t.stdout, v); err != nil {
		return t.fail("output", err)
	}
	return cliio.ExitOK
}
