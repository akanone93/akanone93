// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"bytes"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

const simulateUsage = "Usage: plux-ussd simulate [-C dir | --server url --org id --app id --environment-id id [--release n]] [--profile id] [--locale tag] [--dial *847#] [--script file] [--json]\n\n" +
	"The part of plux ussd simulate that plays the session. plux finds the app and passes the token of the server in PLUX_TOKEN."

type simResult struct {
	OK      bool              `json:"ok"`
	Profile string            `json:"profile"`
	Error   string            `json:"error,omitempty"`
	Screens []simulator.Shown `json:"screens"`
}

// readScript reads a script; no error holds a reply.
func readScript(path string) (simulator.Script, error) {
	var s simulator.Script
	data, err := os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return s, cliio.UsageError(err.Error())
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&s) != nil || s.Dial == "" {
		return s, cliio.UsageError(path + " is not a script with dial and steps of reply and expect")
	}
	return s, nil
}

// simulate runs a local project, or an app of the server, on the simulator
// (CLI-009).
func (t tool) simulate(args []string) int {
	const cmd = "ussd simulate"
	var remote serverApp
	var dir, profileID, locale, dial, scriptPath string
	var jsonOut bool
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	set.StringVar(&dir, "C", ".", "the project `directory`")
	set.StringVar(&remote.server, "server", "", "the Plux Server `url` of --app")
	set.StringVar(&remote.org, "org", "", "the organisation `id` of --app")
	set.StringVar(&remote.app, "app", "", "the app `id`")
	set.StringVar(&remote.environment, "environment-id", "", "the `id` of the environment of --app")
	set.Int64Var(&remote.release, "release", 0, "the `number` of the release of --app to play (default the draft)")
	set.StringVar(&profileID, "profile", "simulator", "the gateway profile `id`")
	set.StringVar(&locale, "locale", "", "the person's language `tag`")
	set.StringVar(&dial, "dial", "", "what to dial (asked for when empty)")
	set.StringVar(&scriptPath, "script", "", "a `file` with the replies and expected screens")
	set.BoolVar(&jsonOut, "json", false, "print the result as JSON on stdout")
	if _, code, ok := cliio.Parse(set, args, t.stderr, simulateUsage, 0); !ok {
		return code
	}
	p, err := simulator.ProfileOf(profileID)
	if err != nil {
		return t.fail(cmd, err)
	}
	script, err := optionalScript(scriptPath)
	if err != nil {
		return t.fail(cmd, err)
	}
	var driver simulator.Driver
	if remote.app != "" {
		driver, err = t.serverApp(remote, p.ID, locale)
	} else {
		var code int
		if driver, code, err = t.localApp(dir, jsonOut, p, locale); driver == nil && err == nil {
			return code
		}
	}
	if err != nil {
		return t.fail(cmd, err)
	}
	result := simResult{Profile: p.ID, Screens: []simulator.Shown{}}
	if dial, err = t.dialled(dial, script != nil); err != nil {
		return t.fail(cmd, err)
	}
	err = simulator.NewPhone(driver).Play(context.Background(), simulator.PlayOptions{
		Dial: dial, Script: script,
		Ask: func(secret bool) (string, error) { return t.ask("Reply: ", secret) },
		Show: func(s simulator.Shown) {
			result.Screens = append(result.Screens, s)
			if !jsonOut {
				t.showScreen(s)
			}
		},
	})
	result.OK = err == nil
	if err != nil {
		result.Error = err.Error()
	}
	if jsonOut {
		if code := t.emit(true, result, ""); code != cliio.ExitOK {
			return code
		}
	}
	if err != nil {
		return t.fail(cmd, err)
	}
	return cliio.ExitOK
}

// dialled returns what to dial, which is asked for unless it was given or a
// script says it.
func (t tool) dialled(given string, scripted bool) (string, error) {
	if given != "" || scripted {
		return given, nil
	}
	line, err := t.ask("Dial: ", false)
	if err != nil {
		return "", cliio.UsageError("nothing to dial")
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

// localApp plays the project of a folder. A project that does not compile has
// no driver; what is wrong is then shown, and the code is that of the command.
func (t tool) localApp(dir string, jsonOut bool, p profile.Profile, locale string) (driver simulator.Driver, code int, err error) {
	if st, serr := os.Stat(dir); serr != nil || !st.IsDir() {
		return nil, cliio.ExitUsage, cliio.UsageError(dir + " is not a directory")
	}
	compiled, err := localproject.Compile(dir, true, nil)
	if err != nil {
		return nil, cliio.ExitFailed, err //nolint:wrapcheck // reported as is
	}
	if compiled.Diagnostics.HasErrors() {
		return nil, localproject.Print(compiled.Diagnostics, nil, jsonOut, t.stdout, t.stderr), nil
	}
	driver, err = t.simulator(simulator.Project{Result: compiled, Environment: "development", Profile: p, Locale: locale, Limits: limits.Defaults()})
	return driver, cliio.ExitOK, err
}

// showScreen prints a screen, after the reply that led to it, and the codes
// of what went wrong.
func (t tool) showScreen(s simulator.Shown) {
	if s.Reply != "" {
		_, _ = fmt.Fprintf(t.stdout, "> %s\n", s.Reply)
	}
	_, _ = fmt.Fprintln(t.stdout, s.Text)
	if s.End {
		_, _ = fmt.Fprintln(t.stdout, "(the session ended)")
	}
	if len(s.Problems) > 0 {
		_, _ = fmt.Fprintf(t.stderr, "problems: %s\n", strings.Join(s.Problems, ", "))
	}
}

// ask reads a line a person types, without echo when it is secret.
func (t tool) ask(prompt string, secret bool) (string, error) {
	_, _ = fmt.Fprint(t.stderr, prompt)
	if !secret {
		return cliio.ReadLine(t.stdin) //nolint:wrapcheck // the shared helper names the file or the input
	}
	restore, err := cliio.NoEcho(t.stdin)
	if err != nil {
		return "", err //nolint:wrapcheck // the shared helper names the file or the input
	}
	defer func() {
		restore()
		_, _ = fmt.Fprintln(t.stderr)
	}()
	return cliio.ReadLine(t.stdin) //nolint:wrapcheck // the shared helper names the file or the input
}
