// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package cliio holds what the command-line programs share: their exit codes,
// flags, and how they read files, secrets and a person's input.
package cliio

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net/url"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"strings"

	"connectrpc.com/connect"
)

// The exit codes of the command-line programs (CLI-007).
const (
	ExitOK = 0
	// ExitFailed: the command ran and failed.
	ExitFailed = 1
	// ExitUsage: the command was called wrongly.
	ExitUsage = 2
	// ExitAuth: no credential, or the server refused it.
	ExitAuth = 3
	// ExitUnavailable: the server could not be reached.
	ExitUnavailable = 4
)

// ExitCode returns the exit code of a command that failed with err.
func ExitCode(err error) int {
	var u UsageError
	var ce *connect.Error
	var ue *url.Error
	switch {
	case errors.As(err, &u):
		return ExitUsage
	case errors.As(err, &ce) && ce.Code() == connect.CodeUnauthenticated:
		return ExitAuth
	case errors.As(err, &ce) && ce.Code() == connect.CodeUnavailable, errors.As(err, &ue):
		return ExitUnavailable
	}
	return ExitFailed
}

// PrintJSON prints v as an indented JSON document.
func PrintJSON(w io.Writer, v any) error {
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(v) //nolint:wrapcheck // the writer's own error
}

// UsageError marks a failure as a usage error (exit 2).
type UsageError string

func (e UsageError) Error() string { return string(e) }

// Parse parses a command's flags; positional arguments are returned.
func Parse(set *flag.FlagSet, args []string, stderr io.Writer, usage string, positional int) ([]string, int, bool) {
	set.SetOutput(stderr)
	set.Usage = func() {
		_, _ = fmt.Fprint(set.Output(), usage+"\n\nFlags:\n")
		set.PrintDefaults()
	}
	if err := set.Parse(args); err != nil {
		if errors.Is(err, flag.ErrHelp) {
			return nil, ExitOK, false
		}
		return nil, ExitUsage, false
	}
	if positional >= 0 && set.NArg() != positional {
		set.Usage()
		return nil, ExitUsage, false
	}
	return set.Args(), ExitOK, true
}

// WriteFile writes data through a temporary file and a rename, so a
// reader never sees a partial bundle.
func WriteFile(path string, data []byte) error {
	tmp, err := os.CreateTemp(filepath.Dir(path), ".plux-*")
	if err != nil {
		return fmt.Errorf("write %s: %w", path, err)
	}
	_, werr := tmp.Write(data)
	cerr := tmp.Close()
	if err := errors.Join(werr, cerr, os.Chmod(tmp.Name(), 0o644)); err != nil { //nolint:gosec // G302: build output is meant to be read by other tools.
		_ = os.Remove(tmp.Name()) //nolint:gosec // G703: the output path is the developer's own.
		return fmt.Errorf("write %s: %w", path, err)
	}
	if err := os.Rename(tmp.Name(), path); err != nil { //nolint:gosec // G703: the output path is the developer's own.
		_ = os.Remove(tmp.Name()) //nolint:gosec // G703: the output path is the developer's own.
		return fmt.Errorf("write %s: %w", path, err)
	}
	return nil
}

// Sensitive input (secrets of a connection, a PIN) comes from a file or from
// stdin, never from an argument, and a terminal does not echo it.

// terminal reports whether the command reads from a person's terminal.
func terminal(in io.Reader) bool {
	f, ok := in.(*os.File)
	if !ok {
		return false
	}
	st, err := f.Stat()
	return err == nil && st.Mode()&os.ModeCharDevice != 0
}

// NoEcho turns the terminal's echo off with stty and returns how to turn it
// on again. Where that cannot be done, sensitive input is refused rather
// than shown.
func NoEcho(in io.Reader) (func(), error) {
	f, ok := in.(*os.File)
	if !ok || !terminal(in) {
		return func() {}, nil
	}
	stty := func(arg string) error {
		c := exec.Command("stty", arg) //nolint:gosec,noctx // G204: a constant argument; it answers at once
		c.Stdin = f
		return c.Run()
	}
	if err := stty("-echo"); err != nil {
		return nil, UsageError("the terminal cannot hide input: pipe it in or use a file")
	}
	interrupt := make(chan os.Signal, 1)
	signal.Notify(interrupt, os.Interrupt)
	done := make(chan struct{})
	go func() {
		select {
		case <-interrupt:
			// Leave the terminal as it was, then end as an interrupt does.
			_ = stty("echo")
			signal.Reset(os.Interrupt)
			if p, err := os.FindProcess(os.Getpid()); err == nil {
				_ = p.Signal(os.Interrupt)
			}
		case <-done:
		}
	}()
	return func() {
		signal.Stop(interrupt)
		close(done)
		_ = stty("echo")
	}, nil
}

// ReadLine reads one line without reading past it, so that the next read of
// the same input gets the next line.
func ReadLine(r io.Reader) (string, error) {
	var b strings.Builder
	one := make([]byte, 1)
	for {
		n, err := r.Read(one)
		if n == 1 {
			if one[0] == '\n' {
				return strings.TrimSuffix(b.String(), "\r"), nil
			}
			b.WriteByte(one[0])
		}
		if errors.Is(err, io.EOF) && b.Len() > 0 {
			return b.String(), nil
		}
		if err != nil {
			return "", err //nolint:wrapcheck // the reader's own error
		}
	}
}

// readSecrets reads a JSON object of secrets by field name from a file, or
// from stdin for "-". No error holds any of it.
func readSecrets(in io.Reader, path string) (map[string]string, error) {
	if path == "" {
		return nil, nil
	}
	var data []byte
	var err error
	if path == "-" {
		restore, rerr := NoEcho(in)
		if rerr != nil {
			return nil, rerr
		}
		defer restore()
		if terminal(in) {
			// A person types one line; a pipe may hold an indented document.
			var line string
			line, err = ReadLine(in)
			data = []byte(line)
		} else {
			data, err = io.ReadAll(bufio.NewReader(in))
		}
	} else {
		data, err = os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	}
	if err != nil {
		return nil, UsageError("the secrets cannot be read")
	}
	var out map[string]string
	if json.Unmarshal(data, &out) != nil {
		return nil, UsageError("the secrets are a JSON object of field names and strings")
	}
	return out, nil
}

// Connection is what an administrator fills in for a connection.
type Connection struct {
	Values   map[string]string `json:"values"`
	Secrets  map[string]string `json:"secrets"`
	Networks []string          `json:"networks"`
}

// readConnection reads a connection's file; an unknown key is refused, so
// that a misspelt one cannot silently do nothing. No error holds a value.
func readConnection(path string) (Connection, error) {
	var f Connection
	if path == "" {
		return f, nil
	}
	data, err := os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return f, UsageError(err.Error())
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&f) != nil {
		return f, UsageError(path + " is not a JSON object with values, secrets and networks")
	}
	return f, nil
}

// ReadConnection reads the connection's file and the separate secrets, which
// win over the file's.
func ReadConnection(in io.Reader, path, secretsPath string) (Connection, error) {
	f, err := readConnection(path)
	if err != nil {
		return f, err
	}
	secrets, err := readSecrets(in, secretsPath)
	if err != nil {
		return f, err
	}
	for k, v := range secrets {
		if f.Secrets == nil {
			f.Secrets = map[string]string{}
		}
		f.Secrets[k] = v
	}
	return f, nil
}
