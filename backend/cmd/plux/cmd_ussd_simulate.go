// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"os"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
)

const ussdSimulateUsage = "Usage: plux ussd simulate [-C dir] [--profile id] [--locale tag] [--dial *847#] [--script file] [--json]\n\n" +
	"Compiles the project and dials it on a simulated operator, with the documents' mocks as data. Without --script it asks\n" +
	"for each reply; a reply to a screen that asks for a secret is not echoed. A script is a JSON document\n" +
	`{"dial":"*847#","expect":"first screen","steps":[{"reply":"1","expect":"next screen"}]}` + "\n" +
	"in which an absent expect checks nothing. PLX-9502 and exit code 1 when a screen differs, PLX-9500 for an unknown profile."

// simMSISDN is the number the simulated person calls from.
const simMSISDN = "+251911000000"

// simProject is what a driver runs.
type simProject struct {
	Result  *compiler.Result
	Profile profile.Profile
	// Locale is the person's language, empty for the app's default.
	Locale string
}

// simDriver answers the simulated operator's events with the screens of a
// project.
type simDriver interface {
	adapter.Handler
	// Secret reports whether the screen answered last asks for a secret.
	Secret() bool
}

// ussdScript drives a session and says what each screen must be.
type ussdScript struct {
	Dial   string  `json:"dial"`
	Expect *string `json:"expect"`
	Steps  []struct {
		Reply  string  `json:"reply"`
		Expect *string `json:"expect"`
	} `json:"steps"`
}

// simScreen is a screen of the result; a secret reply is masked.
type simScreen struct {
	Reply string `json:"reply"`
	Text  string `json:"text"`
	End   bool   `json:"end"`
	// Expected is set when the screen differs from the script's.
	Expected *string `json:"expected,omitempty"`
}

type simResult struct {
	OK      bool        `json:"ok"`
	Profile string      `json:"profile"`
	Error   string      `json:"error,omitempty"`
	Screens []simScreen `json:"screens"`
}

// readScript reads a script; no error holds a reply.
func readScript(path string) (ussdScript, error) {
	var s ussdScript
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

// simProfile finds the profile to simulate (PLX-9500).
func simProfile(id string) (profile.Profile, error) {
	all, err := profile.Load()
	if err != nil {
		return profile.Profile{}, err //nolint:wrapcheck // the package's error
	}
	ids := make([]string, 0, len(all))
	for _, p := range all {
		if p.ID == id {
			return p, nil
		}
		ids = append(ids, p.ID)
	}
	return profile.Profile{}, plxerr.New(plxerr.SimulatorProfileInvalid, "there is no gateway profile %s; the profiles are %s", id, strings.Join(ids, ", "))
}

// ussdSimulate runs a local project on the simulator (CLI-009).
func (e env) ussdSimulate(args []string) int {
	const cmd = "ussd simulate"
	var dir, profileID, locale, dial, scriptPath string
	var jsonOut bool
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	set.StringVar(&dir, "C", ".", "the project `directory`")
	set.StringVar(&profileID, "profile", "simulator", "the gateway profile `id`")
	set.StringVar(&locale, "locale", "", "the person's language `tag`")
	set.StringVar(&dial, "dial", "", "what to dial (asked for when empty)")
	set.StringVar(&scriptPath, "script", "", "a `file` with the replies and expected screens")
	set.BoolVar(&jsonOut, "json", false, "print the result as JSON on stdout")
	if _, code, ok := parse(set, args, e.stderr, ussdSimulateUsage, 0); !ok {
		return code
	}
	p, err := simProfile(profileID)
	if err != nil {
		return e.fail(cmd, err)
	}
	var script *ussdScript
	if scriptPath != "" {
		s, err := readScript(scriptPath)
		if err != nil {
			return e.fail(cmd, err)
		}
		script = &s
	}
	if _, ok := project(cmd, dir, e.stderr); !ok {
		return exitUsage
	}
	compiled, err := compileProject(dir, true, nil)
	if err != nil {
		return e.fail(cmd, err)
	}
	if compiled.Diagnostics.HasErrors() {
		return finish(compiled.Diagnostics, nil, jsonOut, e.stdout, e.stderr)
	}
	if e.simulator == nil {
		return e.fail(cmd, errors.New("the project compiles, but this build of plux cannot run sessions: it has no text executor"))
	}
	driver, err := e.simulator(simProject{Result: compiled, Profile: p, Locale: locale})
	if err != nil {
		return e.fail(cmd, err)
	}
	run := simRun{e: e, operator: sim.New(adapter.Config{ID: "simulate"}), driver: driver, script: script, json: jsonOut, result: simResult{Profile: p.ID, Screens: []simScreen{}}}
	run.operator.Attach(driver)
	err = run.play(context.Background(), dial)
	run.result.OK = err == nil
	if err != nil {
		run.result.Error = err.Error()
	}
	if jsonOut {
		if code := e.emit(true, run.result, ""); code != exitOK {
			return code
		}
	}
	if err != nil {
		return e.fail(cmd, err)
	}
	return exitOK
}

// simRun is one session of the simulator.
type simRun struct {
	e        env
	operator *sim.Adapter
	driver   simDriver
	script   *ussdScript
	json     bool
	result   simResult
}

// show records a screen, prints it and compares it with the expected one.
func (r *simRun) show(reply string, got adapter.Reply, expect *string) error {
	screen := simScreen{Reply: reply, Text: got.Text, End: got.End}
	differs := expect != nil && strings.TrimRight(*expect, "\n") != strings.TrimRight(got.Text, "\n")
	if differs {
		screen.Expected = expect
	}
	r.result.Screens = append(r.result.Screens, screen)
	if !r.json {
		if reply != "" {
			_, _ = fmt.Fprintf(r.e.stdout, "> %s\n", reply)
		}
		_, _ = fmt.Fprintln(r.e.stdout, got.Text)
		if got.End {
			_, _ = fmt.Fprintln(r.e.stdout, "(the session ended)")
		}
	}
	if differs {
		return plxerr.New(plxerr.USSDScriptFailed, "screen %d is not the expected one; expected:\n%s", len(r.result.Screens), *expect)
	}
	return nil
}

// ask reads a line a person types, without echo when it is secret.
func (r *simRun) ask(prompt string, secret bool) (string, error) {
	_, _ = fmt.Fprint(r.e.stderr, prompt)
	if !secret {
		return readLine(r.e.stdin)
	}
	restore, err := r.e.noEcho()
	if err != nil {
		return "", err
	}
	defer func() {
		restore()
		_, _ = fmt.Fprintln(r.e.stderr)
	}()
	return readLine(r.e.stdin)
}

func (r *simRun) play(ctx context.Context, dial string) error {
	var first *string
	if r.script != nil {
		dial, first = firstOf(dial, r.script.Dial), r.script.Expect
	}
	if dial == "" {
		line, err := r.ask("Dial: ", false)
		if err != nil {
			return usageError("nothing to dial")
		}
		dial = strings.TrimSpace(line)
	}
	session, got, err := r.operator.Dial(ctx, simMSISDN, dial)
	if err != nil {
		return err //nolint:wrapcheck // the driver's error
	}
	if err := r.show("", got, first); err != nil {
		return err
	}
	for i := 0; ; i++ {
		var text string
		var expect *string
		secret := r.driver.Secret()
		switch {
		case r.script != nil && i == len(r.script.Steps):
			return nil
		case r.script != nil && got.End:
			return plxerr.New(plxerr.USSDScriptFailed, "the session ended with %d steps of the script left", len(r.script.Steps)-i)
		case r.script != nil:
			text, expect = r.script.Steps[i].Reply, r.script.Steps[i].Expect
		case got.End:
			return nil
		default:
			text, err = r.ask("Reply: ", secret)
			if errors.Is(err, io.EOF) {
				return r.operator.Hang(ctx, session) //nolint:wrapcheck // the driver's error
			}
			if err != nil {
				return err
			}
		}
		if got, err = r.operator.Send(ctx, session, text); err != nil {
			return err //nolint:wrapcheck // the driver's error
		}
		if secret {
			text = "****"
		}
		if err := r.show(text, got, expect); err != nil {
			return err
		}
	}
}
