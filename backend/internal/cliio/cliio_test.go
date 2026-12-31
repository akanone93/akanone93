// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package cliio

import (
	"errors"
	"flag"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"connectrpc.com/connect"
)

// Verifies: CLI-007.
func TestExitCode_CLI_007(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		err  error
		want int
	}{
		{UsageError("x"), ExitUsage},
		{connect.NewError(connect.CodeUnauthenticated, errors.New("x")), ExitAuth},
		{connect.NewError(connect.CodeUnavailable, errors.New("x")), ExitUnavailable},
		{&url.Error{Op: "Get", URL: "u", Err: errors.New("x")}, ExitUnavailable},
		{connect.NewError(connect.CodeNotFound, errors.New("x")), ExitFailed},
		{errors.New("x"), ExitFailed},
	} {
		if got := ExitCode(c.err); got != c.want {
			t.Errorf("%v: %d, want %d", c.err, got, c.want)
		}
	}
}

// Verifies: CLI-007.
func TestParse_CLI_007(t *testing.T) {
	t.Parallel()
	for args, want := range map[string]struct {
		code int
		ok   bool
	}{
		"-n 1 file": {ExitOK, true}, "-h": {ExitOK, false}, "-x file": {ExitUsage, false}, "": {ExitUsage, false},
	} {
		var out strings.Builder
		set := flag.NewFlagSet("t", flag.ContinueOnError)
		set.Int("n", 0, "a number")
		_, code, ok := Parse(set, strings.Fields(args), &out, "Usage: t", 1)
		if code != want.code || ok != want.ok || (!ok && !strings.Contains(out.String(), "Usage: t")) {
			t.Errorf("%q: %d %t %q", args, code, ok, out.String())
		}
	}
}

// Verifies: CLI-011.
// The separate secrets win over the file's, a misspelt key is refused, and no
// error shows a value.
func TestReadConnection_CLI_011(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	file := func(name, body string) string {
		path := filepath.Join(dir, name)
		if err := WriteFile(path, []byte(body)); err != nil {
			t.Fatal(err)
		}
		return path
	}
	conn := file("c.json", `{"values":{"url":"u"},"secrets":{"a":"old","b":"kept"},"networks":["10.0.0.0/8"]}`)
	got, err := ReadConnection(strings.NewReader("{\n\"a\": \"new\"\n}"), conn, "-")
	if err != nil || got.Secrets["a"] != "new" || got.Secrets["b"] != "kept" || got.Values["url"] != "u" || len(got.Networks) != 1 {
		t.Errorf("%d secrets, %v", len(got.Secrets), err)
	}
	got, err = ReadConnection(nil, "", file("s.json", `{"a":"only"}`))
	if err != nil || got.Secrets["a"] != "only" {
		t.Errorf("secrets alone: %v", err)
	}
	for name, paths := range map[string][2]string{
		"a misspelt key":     {file("m.json", `{"secret":{"a":"HIDDEN"}}`), ""},
		"no connection":      {filepath.Join(dir, "none"), ""},
		"secrets of numbers": {conn, file("n.json", `{"a":["HIDDEN"]}`)},
		"no secrets":         {conn, filepath.Join(dir, "none")},
	} {
		var usage UsageError
		if _, err := ReadConnection(nil, paths[0], paths[1]); !errors.As(err, &usage) || strings.Contains(err.Error(), "HIDDEN") {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// Verifies: CLI-009.
// A line is read without what follows it, and the last one needs no end.
func TestReadLine_CLI_009(t *testing.T) {
	t.Parallel()
	in := strings.NewReader("one\r\ntwo")
	for _, want := range []string{"one", "two"} {
		if got, err := ReadLine(in); err != nil || got != want {
			t.Errorf("%q, %v", got, err)
		}
	}
	if _, err := ReadLine(in); err == nil {
		t.Error("a line after the end")
	}
	if restore, err := NoEcho(in); err != nil {
		t.Error(err)
	} else {
		restore()
	}
}

// Verifies: CLI-005.
// A failed write leaves neither a partial file nor a temporary one.
func TestWriteFile_CLI_005(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	taken := filepath.Join(dir, "taken")
	if err := os.MkdirAll(filepath.Join(taken, "x"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := WriteFile(taken, []byte("x")); err == nil {
		t.Error("a folder was overwritten")
	}
	if err := WriteFile(filepath.Join(dir, "none", "f"), nil); err == nil {
		t.Error("a file in no folder")
	}
	if left, err := os.ReadDir(dir); err != nil || len(left) != 1 {
		t.Errorf("%d entries are left, %v", len(left), err)
	}
	var out strings.Builder
	if err := PrintJSON(&out, map[string]int{"a": 1}); err != nil || out.String() != "{\n  \"a\": 1\n}\n" {
		t.Errorf("%q, %v", out.String(), err)
	}
}

// Verifies: CLI-011.
// Where the echo cannot be turned off, a secret is refused instead of shown.
// The null device looks like a terminal and has no echo to turn off.
func TestSecretsAreNeverEchoed_CLI_011(t *testing.T) {
	t.Parallel()
	device, err := os.Open(os.DevNull)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = device.Close() }()
	if !terminal(device) {
		t.Skip("the null device of this system is no character device")
	}
	if _, err := NoEcho(device); ExitCode(err) != ExitUsage {
		t.Errorf("no echo: %v", err)
	}
	if _, err := ReadConnection(device, "", "-"); ExitCode(err) != ExitUsage {
		t.Errorf("secrets: %v", err)
	}
	pipe, _, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = pipe.Close() }()
	restore, err := NoEcho(pipe)
	if err != nil {
		t.Fatalf("a pipe has no echo: %v", err)
	}
	restore()
}
