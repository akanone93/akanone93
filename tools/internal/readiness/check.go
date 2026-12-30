// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package readiness

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// lastGate is the number of the gate that ends the plan.
const lastGate = 5

var rowToken = regexp.MustCompile(`^([A-Z][A-Z0-9]*)-(\d{3})(?:–(\d{3}))?$`)

// gateOf is the gate for which a task must be finished; the letters of its ID
// say it.
func gateOf(id string) int {
	area, _, _ := strings.Cut(id, "-")
	switch area {
	case "BAS":
		return 0
	case "FPL", "FWA", "RUN", "CAS":
		return 1
	case "HRD", "ONE":
		return 2
	case "DOC":
		return 3
	case "TST":
		return 4
	default:
		return lastGate
	}
}

func gateName(n int) string { return fmt.Sprintf("G%d", n) }

// gateNumber is the number of a gate, or -1 for a task or decision.
func gateNumber(node string) int {
	if len(node) == 2 && node[0] == 'G' && node[1] >= '0' && node[1] <= '0'+lastGate {
		return int(node[1] - '0')
	}
	return -1
}

// graph holds what each task, gate and decision waits for.
type graph struct {
	tasks     map[string]Task
	decisions map[string]Decision
	after     map[string][]string
}

func newGraph(p *Plan) graph {
	g := graph{tasks: map[string]Task{}, decisions: map[string]Decision{}, after: map[string][]string{}}
	for n := range lastGate + 1 {
		g.after[gateName(n)] = nil
		if n > 0 {
			g.after[gateName(n)] = []string{gateName(n - 1)}
		}
	}
	for _, d := range p.Decisions {
		g.decisions[d.ID] = d
		g.after[d.ID] = nil
		for _, node := range d.NeededFor {
			if gateNumber(node) >= 0 {
				g.after[node] = append(g.after[node], d.ID)
			}
		}
	}
	for _, t := range p.Tasks {
		g.tasks[t.ID] = t
		g.after[t.ID] = t.After
		gate := gateName(gateOf(t.ID))
		g.after[gate] = append(g.after[gate], t.ID)
	}
	return g
}

// all returns everything a node waits for, directly or through others.
func (g graph) all(node string) map[string]bool {
	seen := map[string]bool{}
	todo := slices.Clone(g.after[node])
	for len(todo) > 0 {
		next := todo[len(todo)-1]
		todo = todo[:len(todo)-1]
		if !seen[next] {
			seen[next] = true
			todo = append(todo, g.after[next]...)
		}
	}
	return seen
}

// finished tells whether nothing waits for the node any more.
func (g graph) finished(node string) bool {
	if t, ok := g.tasks[node]; ok {
		return t.State == stateDone
	}
	if d, ok := g.decisions[node]; ok {
		return d.Answered
	}
	return !slices.ContainsFunc(g.after[node], func(n string) bool { return !g.finished(n) })
}

// Check returns every rule the plan breaks, sorted.
func Check(p *Plan, repo *Repository) []string {
	c := checker{plan: p, graph: newGraph(p)}
	c.tasks()
	if len(c.problems) == 0 {
		// Only a plan whose tasks are all known has an order to look at.
		c.order()
	}
	c.sessions()
	c.requirements(repo.Requirements)
	c.findings(repo.Sections)
	slices.Sort(c.problems)
	return c.problems
}

type checker struct {
	plan     *Plan
	graph    graph
	problems []string
}

func (c *checker) report(format string, args ...any) {
	c.problems = append(c.problems, fmt.Sprintf(format, args...))
}

// tasks checks each decision and each task by itself.
func (c *checker) tasks() {
	seen := map[string]bool{}
	once := func(place, id string) {
		if seen[id] {
			c.report("%s: %s stands twice", place, id)
		}
		seen[id] = true
	}
	for _, d := range c.plan.Decisions {
		once(d.Place, d.ID)
		c.decision(d)
	}
	for _, t := range c.plan.Tasks {
		once(t.Place, t.ID)
		c.task(t)
	}
}

// decision checks that what a decision is needed for exists and waits for it.
func (c *checker) decision(d Decision) {
	for _, node := range d.NeededFor {
		t, ok := c.graph.tasks[node]
		switch {
		case ok && !slices.Contains(t.After, d.ID):
			c.report("%s: %s is needed for %s, which does not wait for it", d.Place, d.ID, node)
		case !ok && gateNumber(node) < 0:
			c.report("%s: %s is needed for %s, which does not exist", d.Place, d.ID, node)
		}
	}
}

func (c *checker) task(t Task) {
	if !taskID.MatchString(t.ID) {
		c.report("%s: %q is no number of a task", t.Place, t.ID)
	}
	if !c.plan.Roles[t.Owner] {
		c.report("%s: %s belongs to %q, which is no role", t.Place, t.ID, t.Owner)
	}
	if !slices.Contains([]string{"S", "M", "L", "XL"}, t.Size) {
		c.report("%s: %s has the size %q", t.Place, t.ID, t.Size)
	}
	if !slices.Contains([]string{stateOpen, stateDoing, stateDone}, t.State) {
		c.report("%s: %s has the state %q", t.Place, t.ID, t.State)
	}
	if !c.plan.Details[t.ID] {
		c.report("%s: no heading describes %s", t.Place, t.ID)
	}
	for _, node := range t.After {
		if _, ok := c.graph.after[node]; !ok {
			c.report("%s: %s waits for %s, which does not exist", t.Place, t.ID, node)
		}
	}
}

// order holds the plan to its gates: features, then security, then documents,
// then the final tests, then pre-production.
func (c *checker) order() {
	for _, t := range c.plan.Tasks {
		all := c.graph.all(t.ID)
		if all[t.ID] {
			c.report("%s: %s waits for itself", t.Place, t.ID)
			continue
		}
		c.gates(t, all)
		if t.State != stateDone {
			continue
		}
		for _, node := range t.After {
			if !c.graph.finished(node) {
				c.report("%s: %s is done, but %s is not", t.Place, t.ID, node)
			}
		}
	}
}

// gates checks that a task waits for the gate before its own and for nothing
// that comes after its own gate.
func (c *checker) gates(t Task, all map[string]bool) {
	own := gateOf(t.ID)
	for node := range all {
		if _, ok := c.graph.tasks[node]; ok && gateOf(node) > own {
			c.report("%s: %s belongs to G%d and waits for %s of G%d", t.Place, t.ID, own, node, gateOf(node))
		}
	}
	if own > 1 && !t.Early && !all[gateName(own-1)] {
		c.report("%s: %s does not wait for G%d and is not marked early", t.Place, t.ID, own-1)
	}
}

// sessions compares the order of each session with the tasks of its role.
func (c *checker) sessions() {
	mine := map[string][]string{}
	for _, t := range c.plan.Tasks {
		mine[t.Owner] = append(mine[t.Owner], t.ID)
	}
	for role := range c.plan.Roles {
		order := c.plan.Orders[role]
		for _, id := range mine[role] {
			if !slices.Contains(order, id) {
				c.report("sessions.md: the order of %s lacks %s", role, id)
			}
		}
		for i, id := range order {
			if !slices.Contains(mine[role], id) || slices.Contains(order[:i], id) {
				c.report("sessions.md: the order of %s names %s, which is not its own or stands twice", role, id)
			}
		}
	}
}

// requirements gives every open row to exactly one task and every area of the
// wallet to exactly one review.
func (c *checker) requirements(reqs []Requirement) {
	known := map[string]Requirement{}
	for _, r := range reqs {
		if old, ok := known[r.ID]; ok && old.Wallet != r.Wallet {
			c.report("%s stands in both specifications", r.ID)
		}
		known[r.ID] = r
	}
	h := holders{checker: c, known: known, row: map[string]string{}, review: map[string]string{}}
	for _, t := range c.plan.Tasks {
		h.rows(t.Place, t.ID, t.Rows)
		h.reviews(t)
	}
	h.rows("README.md", "the parked rows", c.plan.Parked)
	for _, r := range reqs {
		c.requirement(r, h.row[r.ID], h.review[r.area()])
	}
}

// holders remembers which task closes a row and which reviews an area.
type holders struct {
	*checker

	known  map[string]Requirement
	row    map[string]string
	review map[string]string
}

func (h *holders) rows(place, id string, tokens []string) {
	for _, token := range tokens {
		ids, ok := expand(token, h.known)
		if !ok {
			h.report("%s: %s names %s, which is no requirement", place, id, token)
		}
		for _, row := range ids {
			if other := h.row[row]; other != "" {
				h.report("%s: %s belongs to %s and to %s", place, row, other, id)
			}
			h.row[row] = id
		}
	}
}

func (h *holders) reviews(t Task) {
	for _, area := range t.Reviews {
		if other := h.review[area]; other != "" {
			h.report("%s: %s and %s review %s", t.Place, other, t.ID, area)
		}
		h.review[area] = t.ID
	}
}

func (c *checker) requirement(r Requirement, holder, reviewer string) {
	if r.open() {
		if holder == "" {
			c.report("%s is %s and belongs to no task", r.ID, r.Status)
		} else if c.graph.tasks[holder].State == stateDone {
			c.report("%s is done, but %s is %s", holder, r.ID, r.Status)
		}
	}
	if r.Wallet && r.unreviewed() {
		if reviewer == "" {
			c.report("%s is %s and no task reviews %s", r.ID, r.Status, r.area())
		} else if c.graph.tasks[reviewer].State == stateDone {
			c.report("%s is done, but %s is %s", reviewer, r.ID, r.Status)
		}
	}
}

// findings gives every section of the open findings to the tasks that close
// it. A closed section leaves both files.
func (c *checker) findings(sections []string) {
	seen := map[string]bool{}
	for _, f := range c.plan.Findings {
		if seen[f.Section] || !slices.Contains(sections, f.Section) {
			c.report("%s: %q is no open finding or stands twice", f.Place, f.Section)
		}
		seen[f.Section] = true
		done := true
		for _, id := range f.Tasks {
			t, ok := c.graph.tasks[id]
			if !ok {
				c.report("%s: %q belongs to %s, which does not exist", f.Place, f.Section, id)
			}
			done = done && t.State == stateDone
		}
		if done {
			c.report("%s: every task of %q is done, but the findings still stand", f.Place, f.Section)
		}
	}
	for _, s := range sections {
		if !seen[s] {
			c.report("%s: %q belongs to no task", walletFindings, s)
		}
	}
}

// expand returns the requirements a cell entry names. Both ends of a range
// must exist; numbers that were never given in between are left out.
func expand(token string, known map[string]Requirement) ([]string, bool) {
	m := rowToken.FindStringSubmatch(token)
	if m == nil {
		return nil, false
	}
	last := m[3]
	if last == "" {
		last = m[2]
	}
	first := m[1] + "-" + m[2]
	_, okFirst := known[first]
	_, okLast := known[m[1]+"-"+last]
	if !okFirst || !okLast || number(last) < number(m[2]) {
		return nil, false
	}
	var ids []string
	for n := number(m[2]); n <= number(last); n++ {
		if id := fmt.Sprintf("%s-%03d", m[1], n); known[id].ID != "" {
			ids = append(ids, id)
		}
	}
	return ids, true
}
