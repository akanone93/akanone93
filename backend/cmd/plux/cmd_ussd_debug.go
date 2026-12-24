// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"flag"
	"fmt"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

const (
	ussdUsageUsage   = "Usage: plux ussd usage --from YYYY-MM-DD --to YYYY-MM-DD [--app id] [--json]\n\nPrints the sessions, screens, push prompts and SMS segments per day.\n"
	ussdNumbersUsage = "Usage: plux ussd test-numbers list|add|remove [flags]\n"
	ussdDebugUsage   = "Usage: plux ussd debug --app id --environment key [--once] [--json]\n\nFollows the sessions of the allowlisted test numbers until interrupted.\n"
)

// debugPoll is how often the dev events are asked for while following.
const debugPoll = 2 * time.Second

// ussdReader makes the client the commands of this file share.
func (e env) ussdReader(c common) (pluxv1connect.UssdServiceClient, error) {
	opt, err := e.authOptions(c)
	if err != nil {
		return nil, err
	}
	var client connect.HTTPClient = http.DefaultClient
	if e.httpClient != nil {
		client = e.httpClient
	}
	return pluxv1connect.NewUssdServiceClient(client, c.server, opt), nil
}

// ussdFlags parses the flags of a command without subcommands.
func (e env) ussdFlags(cmd, usage string, args []string, extra func(*flag.FlagSet)) (common, int, bool) {
	var c common
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	c.register(set, false)
	extra(set)
	if _, code, ok := parse(set, args, e.stderr, usage, 0); !ok {
		return c, code, false
	}
	if err := c.resolve(); err != nil {
		return c, e.fail(cmd, err), false
	}
	return c, exitOK, true
}

// ussdUsageReport prints what was metered (CHN-030).
func (e env) ussdUsageReport(args []string) int {
	var app, from, to string
	c, code, ok := e.ussdFlags("ussd usage", ussdUsageUsage, args, func(set *flag.FlagSet) {
		set.StringVar(&app, "app", "", "only the app with this `id`")
		set.StringVar(&from, "from", "", "the first `day` (UTC)")
		set.StringVar(&to, "to", "", "the last `day` (UTC)")
	})
	if !ok {
		return code
	}
	svc, err := e.ussdReader(c)
	if err != nil {
		return e.fail("ussd usage", err)
	}
	res, err := svc.GetUssdUsage(context.Background(), connect.NewRequest(&pluxv1.GetUssdUsageRequest{OrgId: c.org, AppId: app, From: from, To: to}))
	if err != nil {
		return e.fail("ussd usage", err)
	}
	var text strings.Builder
	text.WriteString("day\tapp\tenvironment\tchannel\tsessions\tscreens\tpushes\tsms segments\n")
	for _, u := range res.Msg.GetUsage() {
		_, _ = fmt.Fprintf(&text, "%s\t%s\t%s\t%s\t%d\t%d\t%d\t%d\n", u.GetDay(), u.GetAppId(), u.GetEnvironment(), u.GetChannel(),
			u.GetSessions(), u.GetScreens(), u.GetPushes(), u.GetSmsSegments())
	}
	return e.emit(c.json, protoViews(res.Msg.GetUsage()), text.String())
}

func testNumberLine(n *pluxv1.UssdTestNumber) string {
	return fmt.Sprintf("%s\tuntil %s\t%s\n", n.GetId(), stamp(n.GetExpiresAt()), n.GetLabel())
}

// ussdTestNumbers allowlists numbers for the debug stream (USSD-038). The
// server asks for a step-up to add one, which the command runs.
func (e env) ussdTestNumbers(args []string) int {
	var app, environment, number, label string
	var ttl time.Duration
	c, rest, code, ok := e.governanceCmd("ussd test-numbers", ussdNumbersUsage, args, map[string]subUsage{
		"list":   {"Usage: plux ussd test-numbers list --app id --environment key [--json]\n", 0},
		"add":    {"Usage: plux ussd test-numbers add --app id --environment key --number +E164 [--label text] [--ttl 24h] [--json]\n\nAllows a number for at most 24 hours. Only its keyed hash is stored.\n", 0},
		"remove": {"Usage: plux ussd test-numbers remove --app id --environment key <id>\n", 1},
	}, func(set *flag.FlagSet) {
		set.StringVar(&app, "app", "", "the app `id`")
		set.StringVar(&environment, "environment", "", "the environment `key`")
		set.StringVar(&number, "number", "", "the `number` in E.164")
		set.StringVar(&label, "label", "", "whose number it is")
		set.DurationVar(&ttl, "ttl", 0, "how long, at most 24h")
	})
	if !ok {
		return code
	}
	cmd := "ussd test-numbers " + args[0]
	svc, err := e.ussdReader(c)
	if err != nil {
		return e.fail(cmd, err)
	}
	ctx := context.Background()
	switch args[0] {
	case "add":
		res, err := svc.AllowUssdTestNumber(ctx, connect.NewRequest(&pluxv1.AllowUssdTestNumberRequest{
			AppId: app, Environment: environment, Number: number, Label: label, TtlSeconds: int64(ttl / time.Second),
		}))
		if err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, protoView(res.Msg.GetTestNumber()), testNumberLine(res.Msg.GetTestNumber()))
	case "remove":
		if _, err := svc.RemoveUssdTestNumber(ctx, connect.NewRequest(&pluxv1.RemoveUssdTestNumberRequest{AppId: app, Environment: environment, Id: rest[0]})); err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, map[string]string{"removed": rest[0]}, "Removed "+rest[0]+".\n")
	}
	res, err := svc.ListUssdTestNumbers(ctx, connect.NewRequest(&pluxv1.ListUssdTestNumbersRequest{AppId: app, Environment: environment}))
	if err != nil {
		return e.fail(cmd, err)
	}
	var text strings.Builder
	for _, n := range res.Msg.GetTestNumbers() {
		text.WriteString(testNumberLine(n))
	}
	return e.emit(c.json, protoViews(res.Msg.GetTestNumbers()), text.String())
}

// ussdDebug follows the sessions of the test numbers (CLI-013, USSD-038). The
// server has redacted the events.
func (e env) ussdDebug(args []string) int {
	var app, environment string
	var once bool
	c, code, ok := e.ussdFlags("ussd debug", ussdDebugUsage, args, func(set *flag.FlagSet) {
		set.StringVar(&app, "app", "", "the app `id`")
		set.StringVar(&environment, "environment", "", "the environment `key`")
		set.BoolVar(&once, "once", false, "print what there is and stop")
	})
	if !ok {
		return code
	}
	svc, err := e.ussdReader(c)
	if err != nil {
		return e.fail("ussd debug", err)
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	var after uint64
	for {
		res, err := svc.ReadUssdDebugEvents(ctx, connect.NewRequest(&pluxv1.ReadUssdDebugEventsRequest{AppId: app, Environment: environment, After: after}))
		if ctx.Err() != nil {
			return exitOK
		}
		if err != nil {
			return e.fail("ussd debug", err)
		}
		for _, d := range res.Msg.GetEvents() {
			after = d.GetSequence()
			if c.json {
				_, _ = fmt.Fprintf(e.stdout, "%s\n", protoView(d))
			} else {
				_, _ = fmt.Fprintln(e.stdout, devEventLine(d))
			}
		}
		// A full answer has more behind it.
		if len(res.Msg.GetEvents()) > 0 {
			continue
		}
		if once {
			return exitOK
		}
		select {
		case <-ctx.Done():
			return exitOK
		case <-time.After(debugPoll):
		}
	}
}
