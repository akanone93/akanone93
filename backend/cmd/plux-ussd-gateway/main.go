// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Command plux-ussd-gateway is the USSD gateway that an institution runs itself:
// it takes a typed secret from the operator, seals it for the application and
// forgets it (docs/guides/ussd-gateway.md).
package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"io"
	"log/slog"
	"os"
	"os/signal"
	"syscall"

	"github.com/nightCode42/plux3/backend/internal/buildinfo"
	"github.com/nightCode42/plux3/backend/internal/ussd/securegw/program"
)

// Exit codes: 0 success, 1 a failure, 2 a usage error.
const (
	exitOK     = 0
	exitFailed = 1
	exitUsage  = 2
)

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	code := run(ctx, os.Args[1:], os.Stdout, os.Stderr)
	stop()
	os.Exit(code)
}

// run serves until ctx ends and returns the exit code.
func run(ctx context.Context, args []string, stdout, stderr io.Writer) int {
	flags := flag.NewFlagSet("plux-ussd-gateway", flag.ContinueOnError)
	flags.SetOutput(stderr)
	path := flags.String("config", "", "the configuration file")
	check := flags.Bool("check", false, "read the configuration, the keys and the text packs, and stop")
	version := flags.Bool("version", false, "print the version")
	if err := flags.Parse(args); err != nil {
		if errors.Is(err, flag.ErrHelp) {
			return exitOK
		}
		return exitUsage
	}
	if *version {
		_, _ = fmt.Fprintln(stdout, "plux-ussd-gateway", buildinfo.Get().Version)
		return exitOK
	}
	if *path == "" || flags.NArg() != 0 {
		_, _ = fmt.Fprintln(stderr, "plux-ussd-gateway: name the configuration with -config")
		return exitUsage
	}
	c, err := program.Load(*path)
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "plux-ussd-gateway:", err)
		return exitUsage
	}
	p, err := program.New(c, slog.New(slog.NewJSONHandler(stderr, nil)))
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "plux-ussd-gateway:", err)
		return exitUsage
	}
	if *check {
		_, _ = fmt.Fprintln(stdout, "The configuration is complete.")
		return exitOK
	}
	if err := p.Run(ctx); err != nil {
		_, _ = fmt.Fprintln(stderr, "plux-ussd-gateway:", err)
		return exitFailed
	}
	return exitOK
}
