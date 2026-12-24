// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"fmt"
	"slices"
	"strconv"
	"strings"
	"text/tabwriter"
	"time"
	"unicode"

	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// plain takes the control characters out of a text on its way to a
// terminal. A model wrote it, or a person who prompted one: an escape
// sequence in it could move the cursor and make one change look like
// another.
func plain(s string) string {
	return strings.Map(func(r rune) rune {
		switch {
		case r == '\n' || r == '\t':
			return ' '
		case unicode.IsControl(r) || unicode.In(r, unicode.Cf):
			return -1
		}
		return r
	}, s)
}

// table aligns rows of cells, without trailing spaces.
func table(rows [][]string) string {
	var b strings.Builder
	w := tabwriter.NewWriter(&b, 0, 4, 2, ' ', 0)
	for _, row := range rows {
		cells := make([]string, len(row))
		for i, cell := range row {
			cells[i] = plain(cell)
		}
		_, _ = fmt.Fprintln(w, strings.TrimRight(strings.Join(cells, "\t"), "\t "))
	}
	_ = w.Flush()
	return b.String()
}

// enumName is the short, lower-case name of an enumeration's value.
func enumName(full, prefix string) string {
	return strings.ToLower(strings.TrimPrefix(full, prefix))
}

func taskName(t pluxv1.AiTask) string {
	if t == pluxv1.AiTask_AI_TASK_UNSPECIFIED {
		return "every other task"
	}
	return enumName(t.String(), "AI_TASK_")
}

func statusName(s pluxv1.AiProposalStatus) string {
	return enumName(s.String(), "AI_PROPOSAL_STATUS_")
}

// by says which model answers and where it runs.
func by(model, provider string, local bool) string {
	where := "at " + provider
	if local {
		where = "inside the installation"
	}
	return "by " + model + ", " + where
}

// firstWords shortens a prompt to one line of a list.
func firstWords(s string) string {
	const most = 60
	if r := []rune(s); len(r) > most {
		return string(r[:most-1]) + "…"
	}
	return s
}

// progressText says what a running request is doing. It holds no counts
// that change all the time, so that each step is one line.
func progressText(u *pluxv1.WatchProposalResponse) string {
	if u.GetStatus() == pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED {
		return "Waiting for its turn"
	}
	switch u.GetStage() {
	case pluxv1.AiStage_AI_STAGE_THINKING:
		return "Thinking"
	case pluxv1.AiStage_AI_STAGE_READING:
		return "Reading about " + plain(strings.Join(u.GetItems(), ", "))
	case pluxv1.AiStage_AI_STAGE_WRITING:
		return "Writing"
	case pluxv1.AiStage_AI_STAGE_CHECKING:
		return "Checking the result"
	case pluxv1.AiStage_AI_STAGE_REPAIRING:
		return fmt.Sprintf("Repairing, attempt %d: %d %s", u.GetAttempt(), u.GetFindings(), plural(int(u.GetFindings()), "finding"))
	case pluxv1.AiStage_AI_STAGE_UNSPECIFIED:
	}
	return ""
}

// proposalText shows a proposal with what can be done next.
func proposalText(p *pluxv1.AiProposal) string {
	var b strings.Builder
	fmt.Fprintf(&b, "Proposal %s: %s", p.GetId(), statusName(p.GetStatus()))
	if p.GetModel() != "" {
		fmt.Fprintf(&b, ", %s, %d tokens", plain(by(p.GetModel(), p.GetProvider(), p.GetLocal())), p.GetUsage().GetInputTokens()+p.GetUsage().GetOutputTokens())
	}
	b.WriteString("\n")
	if p.GetErrorCode() != "" {
		fmt.Fprintf(&b, "%s: %s\n", p.GetErrorCode(), plain(p.GetErrorMessage()))
	}
	b.WriteString(findingsText(p.GetErrors()))
	if p.GetSummary() != "" {
		b.WriteString(plain(p.GetSummary()) + "\n")
	}
	if len(p.GetChanges()) > 0 {
		b.WriteString("\n" + changesText(p.GetChanges()))
	}
	b.WriteString(findingsText(p.GetWarnings()))
	switch p.GetStatus() { //nolint:exhaustive // nothing can be done with the others
	case pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_READY:
		fmt.Fprintf(&b, "\nNothing is in the draft yet. Go on with:\n  plux ai accept %[1]s\n  plux ai refine %[1]s \"…\"\n  plux ai reject %[1]s\n", p.GetId())
	case pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED, pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_RUNNING:
		fmt.Fprintf(&b, "Stop it with:\n  plux ai cancel %s\n", p.GetId())
	}
	return b.String()
}

// findingsText lists findings of the compiler, one per line.
func findingsText(ds []*pluxv1.Diagnostic) string {
	var b strings.Builder
	for _, d := range ds {
		severity := enumName(d.GetSeverity().String(), "SEVERITY_")
		fmt.Fprintf(&b, "%s: %s %s %s\n", plain(d.GetLocation().GetFile()), severity, d.GetCode(), plain(d.GetMessage()))
	}
	return b.String()
}

// opWords are the operations in words.
var opWords = map[string]string{
	"createDocument": "create", "insertNode": "insert", "replaceNode": "replace", "moveNode": "move", "deleteNode": "delete",
	"setValue": "set", "unsetValue": "clear", "removeEntry": "remove",
}

// opWord names the operation of a change.
func opWord(c *pluxv1.AiChange) string {
	if c.GetOp() == "upsertEntry" {
		if len(c.GetBefore()) == 0 {
			return "add"
		}
		return "change"
	}
	return firstOf(opWords[c.GetOp()], c.GetOp())
}

// changesText lists changes with their numbers, what they go with and why
// one touches security.
func changesText(changes []*pluxv1.AiChange) string {
	groups := map[int32][]string{}
	for _, c := range changes {
		groups[c.GetGroup()] = append(groups[c.GetGroup()], strconv.Itoa(int(c.GetId())))
	}
	var rows [][]string
	for _, c := range changes {
		what := c.GetFile()
		if at := strings.TrimSpace(c.GetPath() + " " + c.GetName()); at != "" {
			what += " " + at
		}
		id := strconv.Itoa(int(c.GetId()))
		var notes []string
		if with := slices.DeleteFunc(slices.Clone(groups[c.GetGroup()]), func(s string) bool { return s == id }); len(with) > 0 {
			notes = append(notes, "goes with "+strings.Join(with, ", "))
		}
		if len(c.GetSecurity()) > 0 {
			notes = append(notes, "SECURITY: "+strings.Join(c.GetSecurity(), "; "))
		}
		if c.GetAccepted() {
			notes = append(notes, "accepted")
		}
		rows = append(rows, []string{"  " + id, opWord(c), what, strings.Join(notes, ". ")})
	}
	return table(rows)
}

// acceptedResult says what was written and what was left out.
func acceptedResult(res *pluxv1.ApplyProposalResponse) aiResult {
	view := proposalView(res.GetProposal())
	accepted := 0
	for _, c := range res.GetProposal().GetChanges() {
		if c.GetAccepted() {
			accepted++
		}
	}
	conflicts := make([]map[string]any, 0, len(res.GetConflicts()))
	var b strings.Builder
	fmt.Fprintf(&b, "Accepted %d of %d %s. The result is in the draft; plux export writes it to a directory.\n",
		accepted, len(res.GetProposal().GetChanges()), plural(len(res.GetProposal().GetChanges()), "change"))
	for _, c := range res.GetConflicts() {
		conflicts = append(conflicts, map[string]any{"change": c.GetChange(), "reason": c.GetReason()})
		fmt.Fprintf(&b, "Left out, because the draft has changed: %d, %s\n", c.GetChange(), plain(c.GetReason()))
	}
	return aiResult{view: map[string]any{"proposal": view, "conflicts": conflicts}, text: b.String()}
}

// proposalView is the JSON form of a proposal.
func proposalView(p *pluxv1.AiProposal) map[string]any {
	changes := make([]map[string]any, 0, len(p.GetChanges()))
	for _, c := range p.GetChanges() {
		changes = append(changes, map[string]any{
			"id": c.GetId(), "group": c.GetGroup(), "op": c.GetOp(), "file": c.GetFile(), "target": c.GetTarget(), "node": c.GetNode(),
			"slot": c.GetSlot(), "index": c.GetIndex(), "path": c.GetPath(), "name": c.GetName(),
			"before": rawJSON(c.GetBefore()), "after": rawJSON(c.GetAfter()), "security": nonNil(c.GetSecurity()), "accepted": c.GetAccepted(),
		})
	}
	return map[string]any{
		"id": p.GetId(), "appId": p.GetAppId(), "pluginId": p.GetPluginId(), "task": taskName(p.GetTask()), "status": statusName(p.GetStatus()),
		"prompt": p.GetPrompt(), "document": p.GetDocument(), "nodeIds": nonNil(p.GetNodeIds()), "follows": p.GetFollows(),
		"provider": p.GetProvider(), "model": p.GetModel(), "local": p.GetLocal(), "promptVersion": p.GetPromptVersion(),
		"usage": usageView(p.GetUsage()), "usageEstimated": p.GetUsageEstimated(), "summary": p.GetSummary(), "changes": changes,
		"warnings": findingViews(p.GetWarnings()), "errorCode": p.GetErrorCode(), "errorMessage": p.GetErrorMessage(), "errors": findingViews(p.GetErrors()),
		"createdAt": timeView(p.GetCreatedAt()), "finishedAt": timeView(p.GetFinishedAt()), "decidedAt": timeView(p.GetDecidedAt()), "expiresAt": timeView(p.GetExpiresAt()),
	}
}

// timeView is a time in RFC 3339; nil for none.
func timeView(t *timestamppb.Timestamp) any {
	if t == nil {
		return nil
	}
	return t.AsTime().Format(time.RFC3339)
}

func findingViews(ds []*pluxv1.Diagnostic) []map[string]any {
	out := make([]map[string]any, 0, len(ds))
	for _, d := range ds {
		out = append(out, map[string]any{
			"code": d.GetCode(), "reason": d.GetReason(), "severity": enumName(d.GetSeverity().String(), "SEVERITY_"),
			"file": d.GetLocation().GetFile(), "path": d.GetLocation().GetPath(), "message": d.GetMessage(), "fix": d.GetFix(),
		})
	}
	return out
}

func usageView(u *pluxv1.AiUsage) map[string]any {
	return map[string]any{
		"requests": u.GetRequests(), "calls": u.GetCalls(), "inputTokens": u.GetInputTokens(), "outputTokens": u.GetOutputTokens(), "cachedTokens": u.GetCachedTokens(),
	}
}

func limitViews(ls []*pluxv1.LimitUsage) []map[string]any {
	out := make([]map[string]any, 0, len(ls))
	for _, l := range ls {
		out = append(out, map[string]any{"key": l.GetKey(), "scope": l.GetScope(), "used": l.GetValue(), "limit": l.GetEffective(), "warning": l.GetWarning()})
	}
	return out
}

func limitsText(ls []*pluxv1.LimitUsage) string {
	if len(ls) == 0 {
		return ""
	}
	rows := make([][]string, 0, len(ls))
	for _, l := range ls {
		note := ""
		if l.GetWarning() {
			note = "nearly used up"
		}
		rows = append(rows, []string{l.GetKey(), fmt.Sprintf("%d of %d", l.GetValue(), l.GetEffective()), note})
	}
	return "\n" + table(rows)
}
