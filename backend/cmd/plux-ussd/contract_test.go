// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"bufio"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/cliio"
)

// Verifies: CLI-011.
// The simulator profile runs the whole suite by itself and writes a report.
func TestUssdContractSimulator_CLI_011(t *testing.T) {
	t.Parallel()
	report := filepath.Join(t.TempDir(), "report.json")
	var out, errOut strings.Builder
	c := newTool(strings.NewReader(""), &out, &errOut)
	if code := c.run([]string{"contract", "--profile", "simulator", "--report", report}); code != cliio.ExitOK {
		t.Fatalf("%d %q %q", code, out.String(), errOut.String())
	}
	for _, line := range []string{"PASS\tready", "PASS\tsession", "PASS\tend", "PASS\tabort", "PASS\tcapabilities"} {
		if !strings.Contains(out.String(), line) {
			t.Errorf("no %q in %q", line, out.String())
		}
	}
	if b, err := os.ReadFile(report); err != nil || !strings.Contains(string(b), `"passed": true`) {
		t.Errorf("report: %v", err)
	}
	for _, args := range [][]string{{}, {"--profile", "nope"}, {"--profile", "africastalking"}} {
		if code := c.run(append([]string{"contract"}, args...)); code != cliio.ExitUsage {
			t.Errorf("%v: %d", args, code)
		}
	}
}

// person plays the provider and the person at the phone from the command's
// own prompts: it posts what a step asks for and confirms the screen.
func person(prompts io.Reader, answers io.Writer, target, number, answer string) {
	text := []string{}
	lines := bufio.NewScanner(prompts)
	for lines.Scan() {
		line := lines.Text()
		reply, isReply := strings.CutPrefix(line, "Reply ")
		switch {
		case strings.HasPrefix(line, "Dial "):
			text = nil
		case isReply:
			text = append(text, reply)
		case strings.HasPrefix(line, "Does "):
			_, _ = io.WriteString(answers, answer+"\n")
			continue
		default:
			continue
		}
		res, err := http.PostForm(target, url.Values{ //nolint:gosec,noctx // G107: the test server
			"sessionId": {"S1"}, "serviceCode": {"*847#"}, "phoneNumber": {number}, "networkCode": {"63902"}, "text": {strings.Join(text, "*")},
		})
		if err == nil {
			_ = res.Body.Close()
		}
	}
}

// Verifies: CLI-011.
// Against a provider that calls over HTTP the command serves the connection,
// takes a person through the steps and prints neither secret nor number. A
// screen that did not show fails the case.
func TestUssdContractProvider_CLI_011(t *testing.T) {
	t.Parallel()
	const number = "+254700000001"
	secret := strings.Repeat("p", 32)
	config := writeTemp(t, "c.json", `{"secrets":{"pathSecret":"`+secret+`"},"networks":["127.0.0.0/8"]}`)
	for answer, want := range map[string]int{"y": cliio.ExitOK, "n": cliio.ExitFailed} {
		l, err := (&net.ListenConfig{}).Listen(t.Context(), "tcp", "127.0.0.1:0")
		if err != nil {
			t.Fatal(err)
		}
		address := l.Addr().String()
		if err := l.Close(); err != nil {
			t.Fatal(err)
		}
		promptsR, promptsW := io.Pipe()
		answersR, answersW := io.Pipe()
		var out strings.Builder
		c := newTool(answersR, &out, promptsW)
		go person(promptsR, answersW, "http://"+address+"/at/"+secret, number, answer)
		code := c.run([]string{"contract", "--profile", "africastalking", "--config", config, "--msisdn", number, "--listen", address, "--wait", "10s"})
		_ = promptsW.Close()
		got := out.String()
		if code != want || strings.Contains(got, secret) || strings.Contains(got, number) {
			t.Errorf("answer %s: %d %q", answer, code, got)
		}
		if answer == "y" && (!strings.Contains(got, "PASS\tsession") || !strings.Contains(got, "SKIP\tend")) {
			t.Errorf("cases: %q", got)
		}
	}
}
