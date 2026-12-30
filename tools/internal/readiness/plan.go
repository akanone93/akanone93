// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package readiness

import (
	"bufio"
	"fmt"
	"io/fs"
	"path"
	"regexp"
	"slices"
	"strings"
)

// States of a task.
const (
	stateOpen  = "open"
	stateDoing = "doing"
	stateDone  = "done"
)

const (
	// taskColumns, decisionColumns and parkedColumns are the headers of the
	// tables the plan consists of.
	taskColumns     = "ID | Task | Owner | After | Size | State | Rows"
	decisionColumns = "No. | Question | Recommendation | Needed for | State"
	parkedColumns   = "Parked rows | Why"
	roleColumns     = "Role | Holds | Works on | Must never"
	findingColumns  = "Section of the open findings | Tasks"

	none         = "—"
	early        = "early"
	reviewMarker = "review:"
)

// Task is one line of the register.
type Task struct {
	ID    string
	Title string
	Owner string
	Size  string
	State string
	// Early marks a task that may begin before the gate of the stage before.
	Early bool
	// After are the tasks, gates and decisions the task waits for.
	After []string
	// Rows are the requirements the task closes, as written: single
	// identifiers and ranges.
	Rows []string
	// Reviews are the areas of the wallet's specification the task reviews.
	Reviews []string
	// Place is the file and line of the task.
	Place string
}

// Decision is a question to the maintainer.
type Decision struct {
	ID        string
	NeededFor []string
	Answered  bool
	Place     string
}

// Finding is a section of the wallet's open findings and the tasks that close
// it.
type Finding struct {
	Section string
	Tasks   []string
	Place   string
}

// Plan is the parsed plan.
type Plan struct {
	Tasks     []Task
	Decisions []Decision
	Findings  []Finding
	Parked    []string
	Roles     map[string]bool
	// Orders are the tasks of each role in the order of the session file.
	Orders map[string][]string
	// Details are the tasks a heading describes.
	Details map[string]bool
}

const taskPattern = `(?:BAS|FPL|FWA|RUN|CAS|HRD|ONE|DOC|TST|PRE)-\d{2}`

var (
	taskID      = regexp.MustCompile(`^` + taskPattern + `$`)
	taskIn      = regexp.MustCompile(taskPattern)
	headingLine = regexp.MustCompile(`^### (.*)$`)
	orderLine   = regexp.MustCompile(`^\*\*Order:\*\* (.*)$`)
)

// Parse reads every Markdown file of the plan's folder. It returns the plan
// and one problem for each line it cannot read.
func Parse(fsys fs.FS) (*Plan, []string, error) {
	names, err := fs.Glob(fsys, "*.md")
	if err != nil {
		return nil, nil, fmt.Errorf("list the plan: %w", err)
	}
	p := &Plan{Roles: map[string]bool{}, Orders: map[string][]string{}, Details: map[string]bool{}}
	r := reader{plan: p}
	for _, name := range names {
		if err := r.file(fsys, name); err != nil {
			return nil, nil, err
		}
	}
	return p, r.problems, nil
}

// reader keeps the state of parsing one file after the other.
type reader struct {
	plan     *Plan
	problems []string
	// table is the header of the table the reader is in.
	table string
	// role is the role whose section the reader is in.
	role string
}

func (r *reader) file(fsys fs.FS, name string) error {
	f, err := fsys.Open(name)
	if err != nil {
		return fmt.Errorf("open the plan: %w", err)
	}
	defer func() { _ = f.Close() }()
	r.table, r.role = "", ""
	scan := bufio.NewScanner(f)
	for n := 1; scan.Scan(); n++ {
		r.line(scan.Text(), fmt.Sprintf("%s:%d", path.Base(name), n))
	}
	if err := scan.Err(); err != nil {
		return fmt.Errorf("read %s: %w", name, err)
	}
	return nil
}

func (r *reader) line(text, place string) {
	if !strings.HasPrefix(text, "|") {
		r.table = ""
		if m := headingLine.FindStringSubmatch(text); m != nil {
			r.role = strings.Trim(m[1], "` ")
			r.details(m[1])
		}
		if m := orderLine.FindStringSubmatch(text); m != nil {
			r.plan.Orders[r.role] = append(r.plan.Orders[r.role], strings.Fields(m[1])...)
		}
		return
	}
	cells := strings.Split(strings.Trim(text, "| "), "|")
	for i := range cells {
		cells[i] = strings.TrimSpace(cells[i])
	}
	if r.table == "" {
		r.table = strings.Join(cells, " | ")
		return
	}
	if strings.HasPrefix(cells[0], "---") {
		return
	}
	r.row(cells, place)
}

func (r *reader) row(cells []string, place string) {
	want := len(strings.Split(r.table, " | "))
	switch r.table {
	case taskColumns, decisionColumns, parkedColumns, roleColumns, findingColumns:
		if len(cells) != want {
			r.problems = append(r.problems, fmt.Sprintf("%s: %d cells instead of %d", place, len(cells), want))
			return
		}
	default:
		return
	}
	switch r.table {
	case taskColumns:
		r.plan.Tasks = append(r.plan.Tasks, task(cells, place))
	case decisionColumns:
		r.plan.Decisions = append(r.plan.Decisions, Decision{
			ID: cells[0], NeededFor: words(cells[3]), Answered: strings.HasPrefix(cells[4], "answered"), Place: place,
		})
		if cells[4] != stateOpen && !strings.HasPrefix(cells[4], "answered") {
			r.problems = append(r.problems, fmt.Sprintf("%s: state %q of %s is neither open nor answered", place, cells[4], cells[0]))
		}
	case findingColumns:
		r.plan.Findings = append(r.plan.Findings, Finding{Section: cells[0], Tasks: words(cells[1]), Place: place})
	case parkedColumns:
		r.plan.Parked = append(r.plan.Parked, words(cells[0])...)
	case roleColumns:
		r.plan.Roles[strings.Trim(cells[0], "`")] = true
	}
}

// details notes every task a heading names; "A-01 to A-04" names those between.
func (r *reader) details(heading string) {
	ids := taskIn.FindAllString(heading, -1)
	for _, id := range ids {
		r.plan.Details[id] = true
	}
	if len(ids) == 2 && strings.Contains(heading, ids[0]+" to "+ids[1]) {
		area, first, _ := strings.Cut(ids[0], "-")
		_, last, _ := strings.Cut(ids[1], "-")
		for n := number(first); n <= number(last); n++ {
			r.plan.Details[fmt.Sprintf("%s-%02d", area, n)] = true
		}
	}
}

func task(cells []string, place string) Task {
	t := Task{ID: cells[0], Title: cells[1], Owner: cells[2], Size: cells[4], State: cells[5], Place: place}
	t.After = words(cells[3])
	if i := slices.Index(t.After, early); i >= 0 {
		t.Early = true
		t.After = slices.Delete(t.After, i, i+1)
	}
	rows, reviews, _ := strings.Cut(cells[6], reviewMarker)
	t.Rows, t.Reviews = words(rows), words(reviews)
	return t
}

// words splits a cell; a dash stands for nothing.
func words(cell string) []string {
	if cell == none {
		return nil
	}
	return strings.Fields(cell)
}

func number(digits string) int {
	n := 0
	for _, d := range digits {
		n = n*10 + int(d-'0')
	}
	return n
}
