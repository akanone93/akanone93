// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"flag"
	"fmt"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const (
	smsUsage          = "Usage: plux sms templates [--json] [project-dir]\n"
	smsTemplatesUsage = "Usage: plux sms templates [--json] [project-dir]\n\n" +
		"Lists and checks the SMS templates of a project: languages present and missing,\n" +
		"parameters, encoding, and segments with the shortest and with typical parameters.\n" +
		"The directory is . unless given. Exit codes: 0 no problem, 1 a problem, 2 usage\n" +
		"error.\n\nFlags:\n"
)

// smsReport is the --json output of sms templates.
type smsReport struct {
	OK          bool                   `json:"ok"`
	Templates   []compiler.SMSTemplate `json:"templates"`
	Diagnostics plxerr.Diagnostics     `json:"diagnostics"`
}

// sms looks after the SMS templates of a project (CLI-014).
func (e env) sms(args []string) int {
	if code, done := e.groupUsage(args, smsUsage); done {
		return code
	}
	if args[0] != "templates" {
		_, _ = fmt.Fprintf(e.stderr, "%s sms: unknown subcommand %q\n\n%s", name, args[0], smsUsage)
		return exitUsage
	}
	return e.smsTemplates(args[1:])
}

func (e env) smsTemplates(args []string) int {
	set := flag.NewFlagSet("sms templates", flag.ContinueOnError)
	jsonOut := set.Bool("json", false, "print the result as JSON on stdout")
	set.Usage = func() {
		_, _ = fmt.Fprint(set.Output(), smsTemplatesUsage)
		set.PrintDefaults()
	}
	set.SetOutput(e.stderr)
	if len(args) == 0 || strings.HasPrefix(args[len(args)-1], "-") {
		args = append(args, ".")
	}
	if code, ok := flags(set, args, e.stderr); !ok {
		return code
	}
	if _, ok := project("sms templates", set.Arg(0), e.stderr); !ok {
		return exitUsage
	}
	res, err := localproject.Compile(set.Arg(0), false, nil)
	if err != nil {
		_, _ = fmt.Fprintf(e.stderr, "%s sms templates: %v\n", name, err)
		return exitFailed
	}
	rep := smsReport{Templates: res.SMSTemplates, Diagnostics: smsDiagnostics(res.Diagnostics)}
	if rep.Templates == nil {
		rep.Templates = []compiler.SMSTemplate{}
	}
	rep.OK = len(rep.Diagnostics) == 0
	var text strings.Builder
	for _, d := range rep.Diagnostics {
		_, _ = fmt.Fprintln(&text, d.String())
	}
	for _, t := range rep.Templates {
		writeSMSTemplate(&text, t)
		for _, l := range t.Languages {
			rep.OK = rep.OK && l.Encoding != ""
		}
	}
	if len(rep.Templates) == 0 {
		text.WriteString("No SMS templates.\n")
	}
	if code := e.emit(*jsonOut, rep, text.String()); code != exitOK {
		return code
	}
	if !rep.OK {
		return exitFailed
	}
	return exitOK
}

// smsDiagnostics keeps the compiler's errors, since one anywhere may keep a
// template from being checked, and what it says about templates.
func smsDiagnostics(all plxerr.Diagnostics) plxerr.Diagnostics {
	out := plxerr.Diagnostics{}
	for _, d := range all {
		if d.Severity == plxerr.SeverityError || d.Code == plxerr.SMSTemplateInvalid {
			out = append(out, d)
		}
	}
	return out
}

func writeSMSTemplate(b *strings.Builder, t compiler.SMSTemplate) {
	params := make([]string, 0, len(t.Params))
	for _, p := range t.Params {
		required := ""
		if p.Required {
			required = ", required"
		}
		params = append(params, p.Name+" "+p.Type+required)
	}
	fmt.Fprintf(b, "%s/%s (%s)\n", t.Plugin, t.Key, strings.Join(params, "; "))
	for _, l := range t.Languages {
		if l.Encoding == "" {
			fmt.Fprintf(b, "  %s\tcannot be computed from sample parameters\n", l.Language)
			continue
		}
		fmt.Fprintf(b, "  %s\t%s\t%d segments shortest, %d typical\n", l.Language, l.Encoding, l.Shortest, l.Typical)
	}
	if len(t.Missing) > 0 {
		fmt.Fprintf(b, "  missing: %s\n", strings.Join(t.Missing, ", "))
	}
}
