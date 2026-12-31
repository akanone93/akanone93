// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"runtime"
	"strings"
)

// ussdProgramName is the program that plays sessions and tests connections. It
// is a program of its own because it is server code under the AGPL, which plux
// must not link (ADR-0022).
const ussdProgramName = "plux-ussd"

const ussdSimulateUsage = "Usage: plux ussd simulate [-C dir | --app id [--environment key] [--release n]] [--profile id] [--locale tag] [--dial *847#] [--script file] [--json]\n\n" +
	"Compiles the project and dials it on a simulated operator, with the documents' mocks as data: no API is called, every\n" +
	"PIN is right and nothing is stored. With --app it plays that app of the server in the same way: the release --release, or\n" +
	"the draft without it. The digits after the short code choose from the first screens. Without --script it\n" +
	"asks for each reply; a reply to a screen that asks for a secret is not echoed. A script is a JSON document\n" +
	`{"dial":"*847#","expect":"first screen","steps":[{"reply":"1","expect":"next screen"}]}` + "\n" +
	"in which an absent expect checks nothing. PLX-9502 and exit code 1 when a screen differs, PLX-9500 for an unknown profile.\n" +
	"The session is played by the program " + ussdProgramName + ", which is installed beside plux."

// ussdSimulate starts the program that plays a local project, or an app of the
// server, which it finds first (CLI-009).
func (e env) ussdSimulate(args []string) int {
	const cmd = "ussd simulate"
	var c common
	var environment string
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	c.register(set, true)
	set.StringVar(&environment, "environment", "", "the `key` of the environment of --app (default development)")
	release := set.Int64("release", 0, "the `number` of the release of --app to play (default the draft)")
	set.String("profile", "simulator", "the gateway profile `id`")
	set.String("locale", "", "the person's language `tag`")
	set.String("dial", "", "what to dial (asked for when empty)")
	set.String("script", "", "a `file` with the replies and expected screens")
	if _, code, ok := parse(set, args, e.stderr, ussdSimulateUsage, 0); !ok {
		return code
	}
	pass := []string{"simulate"}
	set.Visit(func(f *flag.Flag) {
		switch f.Name {
		case "server", "org", "app", "environment":
		default:
			pass = append(pass, "--"+f.Name+"="+f.Value.String())
		}
	})
	if c.app == "" && environment == "" && *release == 0 {
		return e.ussdProgram(e, pass, nil)
	}
	if err := c.resolve(); err != nil {
		return e.fail(cmd, err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail(cmd, err)
	}
	if c.app == "" {
		return e.fail(cmd, usageError("no app: pass --app or point the project at one with plux init"))
	}
	id, err := environmentID(context.Background(), cl, c.app, firstOf(environment, "development"))
	if err != nil {
		return e.fail(cmd, err)
	}
	pass = append(pass, "--server="+c.server, "--org="+c.org, "--app="+c.app, "--environment-id="+id)
	return e.ussdProgram(e, pass, []string{tokenEnv + "=" + cl.token})
}

// ussdContract starts the program that runs the contract suite (CLI-011).
func (e env) ussdContract(args []string) int {
	return e.ussdProgram(e, append([]string{"contract"}, args...), nil)
}

// findUssdProgram looks beside this program first, then on the PATH. A folder
// that PATH names relative to the working directory is not searched.
func findUssdProgram() (string, error) {
	file := ussdProgramName
	if runtime.GOOS == "windows" {
		file += ".exe"
	}
	if self, err := os.Executable(); err == nil {
		if real, err := filepath.EvalSymlinks(self); err == nil {
			self = real
		}
		beside := filepath.Join(filepath.Dir(self), file)
		if st, err := os.Stat(beside); err == nil && st.Mode().IsRegular() {
			return beside, nil
		}
	}
	path, err := exec.LookPath(file)
	if err != nil {
		return "", errors.New("the program " + ussdProgramName + " is missing: install it beside plux or on the PATH, from the same release")
	}
	return path, nil
}

// runUssdProgram runs the program on this terminal. It gets the token of the
// server only in vars, when it needs one.
func (e env) runUssdProgram(args, vars []string) int {
	path, err := findUssdProgram()
	if err != nil {
		return e.fail("ussd", err)
	}
	// An interrupt reaches both programs. This one waits for the other, which
	// gives the terminal back first.
	interrupt := make(chan os.Signal, 1)
	signal.Notify(interrupt, os.Interrupt)
	defer signal.Stop(interrupt)
	c := exec.Command(path, args...) //nolint:gosec,noctx // G204: the program that belongs to this one; a person ends it
	c.Stdin, c.Stdout, c.Stderr = e.stdin, e.stdout, e.stderr
	for _, v := range os.Environ() {
		if !strings.HasPrefix(v, tokenEnv+"=") {
			c.Env = append(c.Env, v)
		}
	}
	c.Env = append(c.Env, vars...)
	err = c.Run()
	var ended *exec.ExitError
	switch {
	case errors.As(err, &ended) && ended.ExitCode() > 0:
		return ended.ExitCode()
	case err != nil:
		return e.fail("ussd", fmt.Errorf("%s: %w", ussdProgramName, err))
	}
	return exitOK
}
