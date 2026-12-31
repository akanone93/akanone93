// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"encoding/hex"
	"errors"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
)

// flags parses the flags of a command; it returns false and the exit code
// when the command must stop.
func flags(set *flag.FlagSet, args []string, stderr io.Writer) (int, bool) {
	set.SetOutput(stderr)
	if err := set.Parse(args); err != nil {
		if errors.Is(err, flag.ErrHelp) {
			return exitOK, false
		}
		return exitUsage, false
	}
	if set.NArg() != 1 {
		set.Usage()
		return exitUsage, false
	}
	return exitOK, true
}

// project checks that dir is a directory and returns it as a file system.
func project(cmd, dir string, stderr io.Writer) (fs.FS, bool) {
	st, err := os.Stat(dir)
	if err != nil || !st.IsDir() {
		_, _ = fmt.Fprintf(stderr, "%s %s: %s is not a directory\n", name, cmd, dir)
		return nil, false
	}
	return os.DirFS(dir), true
}

// validate checks a project directory offline (CLI-005).
func validate(args []string, stdout, stderr io.Writer) int {
	set := flag.NewFlagSet("validate", flag.ContinueOnError)
	jsonOut := set.Bool("json", false, "print the result as JSON on stdout")
	set.Usage = func() {
		_, _ = fmt.Fprint(set.Output(), "Usage: plux validate [--json] <project-dir>\n\n"+
			"Validates a project in the Git layout without a server. Exit codes:\n"+
			"0 no errors, 1 the project has errors, 2 usage error.\n\nFlags:\n")
		set.PrintDefaults()
	}
	if code, ok := flags(set, args, stderr); !ok {
		return code
	}
	if _, ok := project("validate", set.Arg(0), stderr); !ok {
		return exitUsage
	}
	res, err := localproject.Compile(set.Arg(0), false, nil)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "%s validate: %v\n", name, err)
		return exitFailed
	}
	return localproject.Print(res.Diagnostics, nil, *jsonOut, stdout, stderr)
}

// build compiles a project directory into bundles offline (CLI-005).
func build(args []string, stdout, stderr io.Writer) int {
	set := flag.NewFlagSet("build", flag.ContinueOnError)
	jsonOut := set.Bool("json", false, "print the result as JSON on stdout")
	dev := set.Bool("dev", false, "build development bundles, which embed their source maps")
	out := set.String("o", "", "the output `directory` (required)")
	set.Usage = func() {
		_, _ = fmt.Fprint(set.Output(), "Usage: plux build [--dev] [--json] -o <out-dir> <project-dir>\n\n"+
			"Compiles a project in the Git layout into bundles without a server: the app bundle\n"+
			"in <out-dir>/app/<key>.pxb and one bundle per plugin in <out-dir>/plugins/<key>.pxb;\n"+
			"release builds write each source map beside its bundle as <key>.sourcemap.\n"+
			"Exit codes: 0 built, 1 the project has errors or the output cannot be written,\n"+
			"2 usage error.\n\nFlags:\n")
		set.PrintDefaults()
	}
	if code, ok := flags(set, args, stderr); !ok {
		return code
	}
	if *out == "" {
		set.Usage()
		return exitUsage
	}
	if _, ok := project("build", set.Arg(0), stderr); !ok {
		return exitUsage
	}
	e := env{stdout: stdout, stderr: stderr}
	ctx, cancel := e.context()
	defer cancel()
	res, err := localproject.Compile(set.Arg(0), *dev, localModules{e: e, ctx: ctx, project: set.Arg(0)})
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "%s build: %v\n", name, err)
		return exitFailed
	}
	if res.Diagnostics.HasErrors() {
		return localproject.Print(res.Diagnostics, nil, *jsonOut, stdout, stderr)
	}
	var infos []localproject.Bundle
	for i, b := range append([]*compiler.Bundle{res.App}, res.Plugins...) {
		role, dir := "plugin", "plugins"
		if i == 0 {
			role, dir = "app", "app"
		}
		info, err := write(*out, dir, role, b)
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "%s build: %v\n", name, err)
			return exitFailed
		}
		infos = append(infos, info)
	}
	return localproject.Print(res.Diagnostics, infos, *jsonOut, stdout, stderr)
}

// write writes a bundle and its release source map.
func write(out, dir, role string, b *compiler.Bundle) (localproject.Bundle, error) {
	info := localproject.Bundle{
		Role: role, Key: b.Key, ID: uuid7.UUID(b.ID).String(), Development: b.SourceMap == nil,
		File: filepath.Join(out, dir, b.Key+".pxb"), Size: len(b.Data), Hash: hex.EncodeToString(b.Hash[:]), Features: b.Features,
	}
	if err := os.MkdirAll(filepath.Join(out, dir), 0o755); err != nil { //nolint:gosec // G301: build output is meant to be read by other tools.
		return info, fmt.Errorf("create the output directory: %w", err)
	}
	if err := cliio.WriteFile(info.File, b.Data); err != nil {
		return info, err //nolint:wrapcheck // the shared helper names the file
	}
	if b.SourceMap != nil {
		info.SourceMap = filepath.Join(out, dir, b.Key+".sourcemap")
		if err := cliio.WriteFile(info.SourceMap, b.SourceMap); err != nil {
			return info, err //nolint:wrapcheck // the shared helper names the file
		}
	}
	return info, nil
}
