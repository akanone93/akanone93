// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const (
	smsKeyID  = "01a0c450-6c00-7002-8000-00000000f001"
	smsPlugin = "plugins/loans/plugin.json"
)

// smsProject is the loan calculator with a translated and a computed SMS
// template.
func smsProject(t *testing.T, templates string) string {
	t.Helper()
	dir := t.TempDir()
	if err := os.CopyFS(dir, os.DirFS(projectDir)); err != nil {
		t.Fatal(err)
	}
	edit := func(file string, change func(map[string]any)) {
		path := filepath.Join(dir, filepath.FromSlash(file))
		data, err := os.ReadFile(path) //nolint:gosec // G304: the test's own copy.
		if err != nil {
			t.Fatal(err)
		}
		doc := map[string]any{}
		if err := json.Unmarshal(data, &doc); err != nil {
			t.Fatal(err)
		}
		change(doc)
		if data, err = json.Marshal(doc); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, data, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	edit(smsPlugin, func(d map[string]any) { d["smsTemplates"] = json.RawMessage(templates) })
	edit("translations/keys.json", func(d map[string]any) {
		d["keys"] = append(d["keys"].([]any), json.RawMessage(`{"id":"`+smsKeyID+`","key":"loans.sms",
			"description":"Receipt.","args":[{"name":"code","type":"string"}]}`))
	})
	edit("translations/en.json", func(d map[string]any) {
		d["messages"].(map[string]any)[smsKeyID] = "Code {code}"
	})
	return dir
}

const smsTemplates = `[
	{"id":"01a0c450-6c00-7000-8000-00000000f002","key":"receipt",
	 "params":[{"id":"01a0c450-6c00-7000-8000-00000000f003","name":"code","type":"string","required":true}],
	 "text":{"$t":"` + smsKeyID + `","args":{"code":{"$expr":"params.code"}}}},
	{"id":"01a0c450-6c00-7000-8000-00000000f004","key":"reminder",
	 "params":[{"id":"01a0c450-6c00-7000-8000-00000000f005","name":"due","type":"int","required":true}],
	 "text":{"$expr":"\"ክፍያ በ\" + string(params.due)"}}]`

// Verifies: CLI-014.
// The templates of a project are listed with their languages, parameters,
// encoding and segments; a problem of the compiler exits 1.
func TestSmsTemplates_CLI_014(t *testing.T) {
	t.Parallel()
	var out, errOut strings.Builder
	dir := smsProject(t, smsTemplates)
	code := run([]string{"sms", "templates", "--json", dir}, &out, &errOut)
	var rep smsReport
	if err := json.Unmarshal([]byte(out.String()), &rep); err != nil {
		t.Fatalf("%v: %s %s", err, out.String(), errOut.String())
	}
	if code != exitOK || !rep.OK || len(rep.Templates) != 2 {
		t.Fatalf("%d %s", code, out.String())
	}
	receipt, reminder := rep.Templates[0], rep.Templates[1]
	if l := receipt.Languages; len(l) != 1 || l[0].Language != "en" || l[0].Encoding != "GSM-7" || l[0].Shortest != 1 || l[0].Typical != 1 ||
		strings.Join(receipt.Missing, ",") != "de-DE,am-ET" || receipt.Params[0].Type != "string" || !receipt.Params[0].Required {
		t.Errorf("receipt: %+v", receipt)
	}
	if l := reminder.Languages; len(l) != 1 || l[0].Encoding != "UCS-2" || l[0].Typical != 1 {
		t.Errorf("reminder: %+v", reminder)
	}

	out.Reset()
	if code := run([]string{"sms", "templates", dir}, &out, &errOut); code != exitOK ||
		!strings.Contains(out.String(), "loans/receipt (code string, required)") || !strings.Contains(out.String(), "missing: de-DE, am-ET") {
		t.Errorf("text: %d %q", code, out.String())
	}

	out.Reset()
	bad := smsProject(t, strings.ReplaceAll(smsTemplates, `"params.code"`, `"params.other"`))
	if code := run([]string{"sms", "templates", bad}, &out, &errOut); code != exitFailed || !strings.Contains(out.String(), "PLX-") {
		t.Errorf("problem: %d %q", code, out.String())
	}
	if code := run([]string{"sms", "nope"}, &out, &errOut); code != exitUsage {
		t.Errorf("subcommand: %d", code)
	}
}
