// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package prompts

import (
	"crypto/sha256"
	"embed"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"regexp"
	"slices"
	"strings"
	"text/template"

	"github.com/nightCode42/plux3/backend/internal/ai/frame"
)

// Task is what a person asks AI to do. Each has its own instruction.
type Task string

// The tasks.
const (
	// Page creates a page, or changes a whole one.
	Page Task = "page"
	// Edit changes a selection.
	Edit Task = "edit"
	// Graph creates or changes an action graph.
	Graph Task = "graph"
	// Mock writes example data for data sources.
	Mock Task = "mock"
	// Plugin creates the pages of a plugin and the way from one to the next.
	Plugin Task = "plugin"
)

// Tasks lists the tasks.
func Tasks() []Task { return []Task{Page, Edit, Graph, Mock, Plugin} }

//go:embed *.tmpl
var files embed.FS

//go:embed example.json
var example string

// Prompts writes every message a model gets. It is immutable and safe for
// concurrent use.
type Prompts struct {
	templates *template.Template
	system    string
	// versions holds the version of each template by name.
	versions map[string]string
	digest   string
}

// version matches the line that carries a template's version.
var version = regexp.MustCompile(`(?m)^version: (\d+)$`)

// New reads the templates and renders the instructions that are the same in
// every conversation.
func New(f *frame.Frame) (*Prompts, error) {
	p := &Prompts{versions: map[string]string{}}
	var err error
	if p.templates, err = template.New("").Option("missingkey=error").Funcs(template.FuncMap{"join": strings.Join}).ParseFS(files, "*.tmpl"); err != nil {
		return nil, fmt.Errorf("prompts: %w", err)
	}
	names, err := fs.Glob(files, "*.tmpl")
	if err != nil {
		return nil, fmt.Errorf("prompts: %w", err)
	}
	digest := sha256.New()
	for _, name := range names {
		data, err := files.ReadFile(name)
		if err != nil {
			return nil, fmt.Errorf("prompts: %w", err)
		}
		m := version.FindSubmatch(data)
		if m == nil {
			return nil, fmt.Errorf("prompts: %s has no version", name)
		}
		p.versions[strings.TrimSuffix(name, ".tmpl")] = string(m[1])
		digest.Write(data)
	}
	p.system, err = p.render("system", map[string]string{
		"Example": strings.TrimSpace(example), "Structure": f.Structure(), "Functions": f.Functions(), "Index": f.Index(),
	})
	digest.Write([]byte(p.system))
	p.digest = hex.EncodeToString(digest.Sum(nil))[:12]
	return p, err
}

// Version names exactly what a task told the model: the version of its
// instruction and of the common one, and a digest of all texts, which also
// changes with the widgets, actions and schemas of a build. Every result and
// audit record keeps it (AI-051).
func (p *Prompts) Version(t Task) string {
	return fmt.Sprintf("%s-%s.%s+%s", t, p.versions[string(t)], p.versions["system"], p.digest)
}

// System returns the first message, the same for every request of a build,
// so that providers can cache it.
func (p *Prompts) System() string { return p.system }

// Request is the second message: the project and what the person asks.
type Request struct {
	Task Task
	// Project is the overview of package brief.
	Project string
	// Plugin is the plugin the work is in. Document is the alias of the
	// document to change, empty for a new one, Kind what it is, and
	// Selection the aliases of the selected nodes.
	Plugin, Document, Kind string
	Selection              []string
	// Locale is the app's default locale, Rounds how often the model may ask.
	Locale string
	Rounds int
	Images int
	// Earlier is what the person asked before, when the request changes an
	// answer that Project already shows.
	Earlier []string
	Prompt  string
}

// Request writes the second message.
func (p *Prompts) Request(r Request) (string, error) {
	switch {
	case !slices.Contains(Tasks(), r.Task):
		return "", fmt.Errorf("prompts: there is no task %q", r.Task)
	case r.Task == Edit && len(r.Selection) == 0:
		return "", errors.New("prompts: an edit needs a selection")
	case r.Task == Mock && r.Document == "":
		return "", errors.New("prompts: example data needs a document")
	case r.Task == Plugin && r.Plugin == "":
		return "", errors.New("prompts: the pages of a plugin need the plugin")
	}
	task, err := p.render(string(r.Task), r)
	if err != nil {
		return "", err
	}
	return p.render("request", map[string]any{
		"Project": r.Project, "Task": strings.TrimSpace(task), "Locale": r.Locale, "Rounds": r.Rounds, "Images": r.Images,
		"Earlier": oneLine(r.Earlier), "Prompt": strings.TrimSpace(r.Prompt),
	})
}

// oneLine writes each text on a line of its own.
func oneLine(texts []string) []string {
	out := make([]string, len(texts))
	for i, text := range texts {
		out[i] = strings.Join(strings.Fields(text), " ")
	}
	return out
}

// Details answers a question of the model. Unknown are the names it asked
// for that do not exist; last tells it that it cannot ask again.
func (p *Prompts) Details(text string, unknown []string, last bool) (string, error) {
	return p.render("details", map[string]any{"Text": strings.TrimSpace(text), "Unknown": unknown, "Last": last})
}

// Refused is an operation that was not applied.
type Refused struct {
	Operation int
	Message   string
}

// Repair is what is wrong with an answer.
type Repair struct {
	// Broken says why the answer could not be read; Applied is how many of
	// its operations were read before.
	Broken  string
	Applied int
	Refused []Refused
	// Findings are the compiler's errors, More how many are left out.
	Findings []string
	More     int
	// Details describe the items the findings are about.
	Details string
}

// Repair writes the message that sends an answer back.
func (p *Prompts) Repair(r Repair) (string, error) { return p.render("repair", r) }

// Continue asks for the rest of an answer that was cut off after some
// complete operations.
func (p *Prompts) Continue(applied int) (string, error) {
	return p.render("continue", map[string]int{"Applied": applied})
}

// render executes a template.
func (p *Prompts) render(name string, data any) (string, error) {
	var out strings.Builder
	if err := p.templates.ExecuteTemplate(&out, name+".tmpl", data); err != nil {
		return "", fmt.Errorf("prompts: %w", err)
	}
	return out.String(), nil
}
