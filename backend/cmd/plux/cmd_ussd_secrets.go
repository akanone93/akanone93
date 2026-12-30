// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"io"
	"os"
	"os/exec"
	"os/signal"
	"strings"
)

// Sensitive input (secrets of a connection, a PIN) comes from a file or from
// stdin, never from an argument, and a terminal does not echo it.

// terminal reports whether the command reads from a person's terminal.
func (e env) terminal() bool {
	f, ok := e.stdin.(*os.File)
	if !ok {
		return false
	}
	st, err := f.Stat()
	return err == nil && st.Mode()&os.ModeCharDevice != 0
}

// noEcho turns the terminal's echo off with stty and returns how to turn it
// on again. Where that cannot be done, sensitive input is refused rather
// than shown.
func (e env) noEcho() (func(), error) {
	f, ok := e.stdin.(*os.File)
	if !ok || !e.terminal() {
		return func() {}, nil
	}
	stty := func(arg string) error {
		c := exec.Command("stty", arg) //nolint:gosec,noctx // G204: a constant argument; it answers at once
		c.Stdin = f
		return c.Run()
	}
	if err := stty("-echo"); err != nil {
		return nil, usageError("the terminal cannot hide input: pipe it in or use a file")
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

// readLine reads one line without reading past it, so that the next read of
// the same input gets the next line.
func readLine(r io.Reader) (string, error) {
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
func (e env) readSecrets(path string) (map[string]string, error) {
	if path == "" {
		return nil, nil
	}
	var data []byte
	var err error
	if path == "-" {
		restore, rerr := e.noEcho()
		if rerr != nil {
			return nil, rerr
		}
		defer restore()
		if e.terminal() {
			// A person types one line; a pipe may hold an indented document.
			var line string
			line, err = readLine(e.stdin)
			data = []byte(line)
		} else {
			data, err = io.ReadAll(bufio.NewReader(e.stdin))
		}
	} else {
		data, err = os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	}
	if err != nil {
		return nil, usageError("the secrets cannot be read")
	}
	var out map[string]string
	if json.Unmarshal(data, &out) != nil {
		return nil, usageError("the secrets are a JSON object of field names and strings")
	}
	return out, nil
}
