// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop

import (
	"fmt"
	"io/fs"
	"maps"
	"slices"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/ai/frame"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// finding is what makes two diagnostics the same: not the pointer, which
// moves when something is added before it.
type finding struct {
	code          plxerr.Code
	file, message string
}

// findings counts diagnostics.
type findings map[finding]int

// count counts the diagnostics of a project.
func count(diags plxerr.Diagnostics) findings {
	out := findings{}
	for _, d := range diags {
		out[key(d)]++
	}
	return out
}

func key(d plxerr.Diagnostic) finding {
	return finding{code: d.Code, file: d.File, message: d.Message}
}

// fresh returns the diagnostics that were not there before: a request is not
// held to problems it did not cause.
func (f findings) fresh(after plxerr.Diagnostics) (errs, others plxerr.Diagnostics) {
	left := maps.Clone(f)
	for _, d := range after {
		if k := key(d); left[k] > 0 {
			left[k]--
			continue
		}
		if d.Severity == plxerr.SeverityError {
			errs = append(errs, d)
		} else {
			others = append(others, d)
		}
	}
	return errs, others
}

// mostFindings bounds the errors sent back at once. The rest often follows
// from the first ones.
const mostFindings = 30

// repair writes the message that sends an answer back, with the details of
// the widgets and actions its errors are about.
func (r *run) repair(a reply, errs plxerr.Diagnostics) (string, error) {
	msg := prompts.Repair{Broken: a.broken, Applied: a.applied}
	for _, p := range a.problems {
		msg.Refused = append(msg.Refused, prompts.Refused{Operation: p.Operation, Message: r.aliases.Describe(p.Message)})
	}
	if len(errs) > mostFindings {
		msg.More = len(errs) - mostFindings
		errs = errs[:mostFindings]
	}
	var about []string
	for _, d := range errs {
		spot := r.aliases.Locate(r.editor.Project(), d.File, d.Path)
		where := d.File
		if spot.Alias != "" {
			where = spot.Alias
		}
		if spot.Path != "" {
			where += " at " + spot.Path
		}
		line := fmt.Sprintf("%s: %s", where, r.aliases.Describe(d.Message))
		if d.Fix != "" {
			line += " — " + d.Fix
		}
		if compiler.HoldsSecret(line) {
			line = fmt.Sprintf("%s: the text looks like a credential; use an invented one that does not", where)
		}
		msg.Findings = append(msg.Findings, line)
		for _, name := range []string{spot.Type, spot.Action} {
			if name != "" && !slices.Contains(about, name) {
				about = append(about, name)
			}
		}
	}
	msg.Details, _ = r.runner.describe(about, r.known)
	text, err := r.runner.prompts.Repair(msg)
	if err != nil {
		return "", fmt.Errorf("loop: %w", err)
	}
	return text, nil
}

// describe writes the details of widgets, actions and types that the
// conversation does not hold yet, and returns the names it does not know.
func (*Runner) describe(names []string, known map[string]bool) (text string, rest []string) {
	return frame.Details(names, known)
}

// filesystem gives the compiler the files of a draft.
func filesystem(files map[string][]byte) fs.FS {
	out := make(fstest.MapFS, len(files))
	for name, data := range files {
		out[name] = &fstest.MapFile{Data: data, Mode: 0o444}
	}
	return out
}
