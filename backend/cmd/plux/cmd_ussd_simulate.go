// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

const ussdSimulateUsage = "Usage: plux ussd simulate [-C dir | --app id [--environment key] [--release n]] [--profile id] [--locale tag] [--dial *847#] [--script file] [--json]\n\n" +
	"Compiles the project and dials it on a simulated operator, with the documents' mocks as data: no API is called, every\n" +
	"PIN is right and nothing is stored. With --app it plays that app of the server in the same way: the release --release, or\n" +
	"the draft without it. The digits after the short code choose from the first screens. Without --script it\n" +
	"asks for each reply; a reply to a screen that asks for a secret is not echoed. A script is a JSON document\n" +
	`{"dial":"*847#","expect":"first screen","steps":[{"reply":"1","expect":"next screen"}]}` + "\n" +
	"in which an absent expect checks nothing. PLX-9502 and exit code 1 when a screen differs, PLX-9500 for an unknown profile."

type simResult struct {
	OK      bool              `json:"ok"`
	Profile string            `json:"profile"`
	Error   string            `json:"error,omitempty"`
	Screens []simulator.Shown `json:"screens"`
}

// newSimulator returns the driver that plays a project (CLI-009).
func newSimulator(p simulator.Project) (simulator.Driver, error) {
	return simulator.NewApp(p) //nolint:wrapcheck // the package's error
}

// readScript reads a script; no error holds a reply.
func readScript(path string) (simulator.Script, error) {
	var s simulator.Script
	data, err := os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return s, usageError(err.Error())
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&s) != nil || s.Dial == "" {
		return s, usageError(path + " is not a script with dial and steps of reply and expect")
	}
	return s, nil
}

// ussdSimulate runs a local project, or an app of the server, on the simulator
// (CLI-009).
func (e env) ussdSimulate(args []string) int {
	const cmd = "ussd simulate"
	var c common
	var environment, profileID, locale, dial, scriptPath string
	var release int64
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	c.register(set, true)
	set.StringVar(&environment, "environment", "", "the `key` of the environment of --app (default development)")
	set.Int64Var(&release, "release", 0, "the `number` of the release of --app to play (default the draft)")
	set.StringVar(&profileID, "profile", "simulator", "the gateway profile `id`")
	set.StringVar(&locale, "locale", "", "the person's language `tag`")
	set.StringVar(&dial, "dial", "", "what to dial (asked for when empty)")
	set.StringVar(&scriptPath, "script", "", "a `file` with the replies and expected screens")
	if _, code, ok := parse(set, args, e.stderr, ussdSimulateUsage, 0); !ok {
		return code
	}
	p, err := simulator.ProfileOf(profileID)
	if err != nil {
		return e.fail(cmd, err)
	}
	script, err := optionalScript(scriptPath)
	if err != nil {
		return e.fail(cmd, err)
	}
	var driver simulator.Driver
	if c.app != "" || environment != "" || release != 0 {
		if err = c.resolve(); err == nil {
			driver, err = e.simulatedApp(c, environment, &pluxv1.SimulateStartRequest{ReleaseSequence: release, Profile: p.ID, Locale: locale})
		}
	} else {
		var code int
		if driver, code, err = e.simulatedProject(cmd, c, p, locale); driver == nil && err == nil {
			return code
		}
	}
	if err != nil {
		return e.fail(cmd, err)
	}
	result := simResult{Profile: p.ID, Screens: []simulator.Shown{}}
	if dial, err = e.dialled(dial, script != nil); err != nil {
		return e.fail(cmd, err)
	}
	err = simulator.NewPhone(driver).Play(context.Background(), simulator.PlayOptions{
		Dial: dial, Script: script,
		Ask: func(secret bool) (string, error) { return e.ask("Reply: ", secret) },
		Show: func(s simulator.Shown) {
			result.Screens = append(result.Screens, s)
			if !c.json {
				e.showScreen(s)
			}
		},
	})
	result.OK = err == nil
	if err != nil {
		result.Error = err.Error()
	}
	if c.json {
		if code := e.emit(true, result, ""); code != exitOK {
			return code
		}
	}
	if err != nil {
		return e.fail(cmd, err)
	}
	return exitOK
}

// dialled returns what to dial, which is asked for unless it was given or a
// script says it.
func (e env) dialled(given string, scripted bool) (string, error) {
	if given != "" || scripted {
		return given, nil
	}
	line, err := e.ask("Dial: ", false)
	if err != nil {
		return "", usageError("nothing to dial")
	}
	return strings.TrimSpace(line), nil
}

// optionalScript reads the script at path; without a path there is none.
func optionalScript(path string) (*simulator.Script, error) {
	if path == "" {
		return nil, nil //nolint:nilnil // no script is no error
	}
	s, err := readScript(path)
	if err != nil {
		return nil, err
	}
	return &s, nil
}

// simulatedProject plays the project of the working folder. A project that
// does not compile has no driver; what is wrong is then shown, and the code is
// that of the command.
func (e env) simulatedProject(cmd string, c common, p profile.Profile, locale string) (driver simulator.Driver, code int, err error) {
	if _, ok := project(cmd, c.dir, e.stderr); !ok {
		return nil, exitUsage, nil
	}
	compiled, err := compileProject(c.dir, true, nil)
	if err != nil {
		return nil, exitOK, err
	}
	if compiled.Diagnostics.HasErrors() {
		return nil, finish(compiled.Diagnostics, nil, c.json, e.stdout, e.stderr), nil
	}
	driver, err = e.simulator(simulator.Project{Result: compiled, Environment: "development", Profile: p, Locale: locale, Limits: limits.Defaults()})
	return driver, exitOK, err
}

// showScreen prints a screen, after the reply that led to it, and the codes
// of what went wrong.
func (e env) showScreen(s simulator.Shown) {
	if s.Reply != "" {
		_, _ = fmt.Fprintf(e.stdout, "> %s\n", s.Reply)
	}
	_, _ = fmt.Fprintln(e.stdout, s.Text)
	if s.End {
		_, _ = fmt.Fprintln(e.stdout, "(the session ended)")
	}
	if len(s.Problems) > 0 {
		_, _ = fmt.Fprintf(e.stderr, "problems: %s\n", strings.Join(s.Problems, ", "))
	}
}

// ask reads a line a person types, without echo when it is secret.
func (e env) ask(prompt string, secret bool) (string, error) {
	_, _ = fmt.Fprint(e.stderr, prompt)
	if !secret {
		return readLine(e.stdin)
	}
	restore, err := e.noEcho()
	if err != nil {
		return "", err
	}
	defer func() {
		restore()
		_, _ = fmt.Fprintln(e.stderr)
	}()
	return readLine(e.stdin)
}
