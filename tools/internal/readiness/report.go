// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package readiness

import (
	"fmt"
	"slices"
	"strings"
)

// Report returns the state of the plan: requirements, gates, and what each
// role can start now. With a role it lists all tasks of this role in the order
// of its session.
func Report(p *Plan, reqs []Requirement, role string) string {
	g := newGraph(p)
	var b strings.Builder
	if role != "" {
		session(&b, p, g, role)
		return b.String()
	}
	counts := map[bool]map[string]int{false: {}, true: {}}
	for _, r := range reqs {
		counts[r.Wallet][r.Status]++
	}
	fmt.Fprintf(&b, "%-10s %6s %6s %6s %10s\n", "", "SPEC", "WIP", "DONE", "WITHDRAWN")
	for _, wallet := range []bool{false, true} {
		n := counts[wallet]
		fmt.Fprintf(&b, "%-10s %6d %6d %6d %10d\n", product(wallet), n["SPEC"], n["WIP"], n["DONE"], n["WITHDRAWN"])
	}
	b.WriteString("\n")
	for n := range lastGate + 1 {
		var all, doing, done int
		for _, t := range p.Tasks {
			if gateOf(t.ID) != n {
				continue
			}
			all++
			switch t.State {
			case stateDoing:
				doing++
			case stateDone:
				done++
			}
		}
		state := "closed"
		if g.finished(gateName(n)) {
			state = "open"
		}
		fmt.Fprintf(&b, "%s %-6s %3d tasks, %3d in work, %3d done\n", gateName(n), state, all, doing, done)
	}
	b.WriteString("\nCan start now:\n")
	roles := make([]string, 0, len(p.Roles))
	for r := range p.Roles {
		roles = append(roles, r)
	}
	slices.Sort(roles)
	for _, r := range roles {
		if now := startable(p, g, r); len(now) > 0 {
			fmt.Fprintf(&b, "  %-11s %s\n", r, strings.Join(now, " "))
		}
	}
	return b.String()
}

func product(wallet bool) string {
	if wallet {
		return "Wallet"
	}
	return "Platform"
}

func session(b *strings.Builder, p *Plan, g graph, role string) {
	for _, id := range p.Orders[role] {
		t := g.tasks[id]
		waits := waitsFor(g, t)
		note := ""
		switch {
		case t.State != stateOpen:
			note = t.State
		case len(waits) == 0:
			note = "start"
		default:
			note = "waits"
		}
		fmt.Fprintf(b, "%-6s %s %-2s %s", note, t.ID, t.Size, t.Title)
		if t.State != stateDone && len(waits) > 0 {
			fmt.Fprintf(b, " (after %s)", strings.Join(waits, ", "))
		}
		b.WriteString("\n")
	}
}

func startable(p *Plan, g graph, role string) []string {
	var now []string
	for _, id := range p.Orders[role] {
		if t := g.tasks[id]; t.State != stateDone && len(waitsFor(g, t)) == 0 {
			now = append(now, id)
		}
	}
	return now
}

// waitsFor returns what must still happen before the task can start.
func waitsFor(g graph, t Task) []string {
	var open []string
	for _, node := range t.After {
		if !g.finished(node) {
			open = append(open, node)
		}
	}
	return open
}
