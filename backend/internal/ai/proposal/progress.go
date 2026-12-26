// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"context"
	"encoding/json"
	"log/slog"
	"maps"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/cache"
)

// Document is a document as a proposal makes it so far, or would make it.
type Document struct {
	Path string `json:"path"`
	// Content is empty for a document that is not there.
	Content json.RawMessage `json:"content,omitempty"`
}

// Step says how far a running request is.
type Step struct {
	Stage loop.Stage `json:"stage"`
	// Items are what the model asked about while it reads; Attempt and
	// Findings are set while it repairs its answer.
	Items    []string `json:"items,omitempty"`
	Attempt  int      `json:"attempt,omitempty"`
	Findings int      `json:"findings,omitempty"`
	// Applied counts the operations that arrived so far.
	Applied int `json:"applied,omitempty"`
	// Documents are the ones that changed since the last step, whole. They
	// are provisional: nothing of them is in the draft (AI-006).
	Documents []Document `json:"documents,omitempty"`
}

// The progress travels in a log of the shared cache. It holds whole
// documents, so it is short, and it may lose entries.
const (
	// progressEvery is the least time between two steps while operations
	// arrive.
	progressEvery = 400 * time.Millisecond
	// progressLog holds that many steps, and every progressWhole-th one all
	// documents that changed so far: whoever starts to read at its beginning
	// has everything after a few steps.
	progressEntries, progressWhole = 16, 8
	// progressTTL removes the log of a request that nobody finishes.
	progressTTL = 10 * time.Minute
)

// progressLog names the log of a request's progress.
func progressLog(organizationID, id string) string { return "ai:" + organizationID + ":" + id }

// progressChannel names the channel that announces it.
func progressChannel(organizationID, id string) string {
	return cache.LogChannel(progressLog(organizationID, id))
}

// stopChannel names the channel that tells the process of a request to look
// whether it still has it.
func stopChannel(organizationID, id string) string { return "ai-stop:" + organizationID + ":" + id }

// reporter writes the progress of a run. It belongs to one goroutine.
type reporter struct {
	s     *Service
	name  string
	log   cache.LogWriter
	last  time.Time
	steps int
	// changed are the documents that changed since the last step, all those
	// since the beginning.
	changed, all map[string]bool
}

// newReporter returns the reporter of a request.
func newReporter(s *Service, organizationID, id string) *reporter {
	return &reporter{
		s: s, name: progressLog(organizationID, id),
		log:     cache.LogWriter{Logs: s.o.Logs, Notifier: s.o.Notifier, MaxLen: progressEntries, TTL: progressTTL},
		changed: map[string]bool{}, all: map[string]bool{},
	}
}

// progress writes a step. While operations arrive it writes at most one
// every progressEvery; the documents of those it leaves out come with the
// next one.
func (r *reporter) progress(ctx context.Context, p loop.Progress) {
	for _, path := range p.Touched {
		r.changed[path], r.all[path] = true, true
	}
	now := time.Now()
	if p.Stage == loop.StageWriting && now.Sub(r.last) < progressEvery {
		return
	}
	paths := r.changed
	if r.steps%progressWhole == 0 {
		paths = r.all
	}
	step := Step{Stage: p.Stage, Items: p.Items, Attempt: p.Attempt, Findings: p.Findings, Applied: p.Applied}
	var err error
	if step.Documents, err = documents(p.Project, paths); err == nil {
		var data []byte
		if data, err = json.Marshal(step); err == nil {
			_, err = r.log.Append(ctx, r.name, data)
		}
	}
	if err != nil {
		// Nobody waits for a step: the next one or the result says more.
		r.s.o.Log.DebugContext(ctx, "a step of an AI request was not shown", slog.Any("error", err))
		return
	}
	r.last, r.changed = now, map[string]bool{}
	r.steps++
}

// documents encodes documents of a project.
func documents(p *ops.Project, paths map[string]bool) ([]Document, error) {
	var out []Document
	for _, path := range slices.Sorted(maps.Keys(paths)) {
		d := p.Document(path)
		if d == nil {
			continue
		}
		content, err := json.Marshal(d.Tree)
		if err != nil {
			return nil, err //nolint:wrapcheck // only logged
		}
		out = append(out, Document{Path: path, Content: content})
	}
	return out, nil
}
