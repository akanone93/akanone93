// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Command readiness checks the plan for pre-production against both
// specifications and prints what can start next.
package main

import (
	"flag"
	"fmt"
	"io"
	"os"
	"path/filepath"

	"github.com/nightCode42/plux3/tools/internal/readiness"
)

// Exit codes: 0 clean, 1 the plan breaks a rule, 2 usage or I/O error.
const (
	exitOK       = 0
	exitFindings = 1
	exitError    = 2
)

func main() {
	os.Exit(run(os.Args[1:], os.Stdout, os.Stderr))
}

func run(args []string, stdout, stderr io.Writer) int {
	fs := flag.NewFlagSet("readiness", flag.ContinueOnError)
	fs.SetOutput(stderr)
	root := fs.String("root", ".", "repository root")
	owner := fs.String("owner", "", "print the tasks of this role in their order")
	if err := fs.Parse(args); err != nil {
		return exitError
	}
	plan, problems, err := readiness.Parse(os.DirFS(filepath.Join(*root, "docs", "plans", "readiness")))
	if err != nil {
		fmt.Fprintln(stderr, "readiness:", err)
		return exitError
	}
	repo, err := readiness.Load(os.DirFS(*root))
	if err != nil {
		fmt.Fprintln(stderr, "readiness:", err)
		return exitError
	}
	if *owner != "" && !plan.Roles[*owner] {
		fmt.Fprintf(stderr, "readiness: %q is no role of the plan\n", *owner)
		return exitError
	}
	problems = append(problems, readiness.Check(plan, repo)...)
	for _, p := range problems {
		fmt.Fprintln(stderr, "✗", p)
	}
	fmt.Fprint(stdout, readiness.Report(plan, repo.Requirements, *owner))
	if len(problems) > 0 {
		fmt.Fprintf(stderr, "%d problems in the plan\n", len(problems))
		return exitFindings
	}
	return exitOK
}
