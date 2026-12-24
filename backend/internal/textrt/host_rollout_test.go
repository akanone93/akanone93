// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

func condition(attribute string, op controldoc.RuleOperator, typ controldoc.ValueType, values ...string) controldoc.Rule {
	return controldoc.Rule{Attribute: attribute, Operator: op, ValueType: typ, Values: values}
}

func arm(name string, weight uint32, control bool) controldoc.AllocationVariant {
	return controldoc.AllocationVariant{Name: name, WeightBP: weight, Control: control}
}

// Verifies: CHN-023.
// Flags and experiments follow the control document for the session's
// subject, keep their values for the whole session, and are the release's
// defaults without one.
func TestAssign_CHN_023(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	r.app.experiments = pxl.Map{"cta": "control", "cta.label": "Buy"}
	r.app.arms = map[string]map[string]pxl.Map{"cta": armProps(pxl.Map{"label": "Buy"}, map[string]pxl.Map{"bold": {"label": "Buy now"}})}
	gold := condition("tier", controldoc.OpEq, controldoc.ValueString, "gold")
	cta := controldoc.Allocation{Key: "cta", Salt: "s1", Variants: []controldoc.AllocationVariant{arm("control", 0, true), arm("bold", 10000, false)}}
	given := func() *Rollouts {
		return &Rollouts{
			Flags: []controldoc.FlagValue{
				{Key: "wide", Type: controldoc.FlagBool, Default: "false", Segments: []controldoc.FlagSegmentValue{{Rule: gold, Value: "true"}}},
				{Key: "share", Type: controldoc.FlagNumber, Default: "1"},
				{Key: "rows", Type: controldoc.FlagNumber, Default: "4.0"},
				{Key: "greeting", Type: controldoc.FlagNumber, Default: "5"},
				{Key: "unknown", Type: controldoc.FlagNumber, Default: "1"},
			},
			Experiments: []controldoc.Allocation{cta, {Key: "unknown"}},
			Consent:     true, Facts: map[string]any{"tier": "gold"},
		}
	}
	store := newMemoryStore()
	open := func(o *Rollouts) *Session {
		h := hostWith(nil)
		h.store = store
		s := hostSession(t, r, h, "tasks", sessionOptions{subject: "user:1", rollouts: o})
		if err := assign(t.Context(), s); err != nil {
			t.Fatal(err)
		}
		return s
	}
	read := func(s *Session, path string) pxl.Value {
		root, name, _ := strings.Cut(path, ".")
		return valueAt(s.top().state.view().read([]string{root}), []string{name})
	}
	s := open(given())
	for path, want := range map[string]pxl.Value{
		"flags.wide": true, "flags.share": 1.0, "flags.rows": int64(4), "flags.greeting": "Hi", "flags.unknown": nil,
		"experiment.cta": "bold", "experiment.cta.label": "Buy now", "app.wide": true,
	} {
		wantValue(t, path, read(s, path), want)
	}
	back, err := restore(r, hostWith(nil), snapshotOf(t, s))
	if err != nil {
		t.Fatal(err)
	}
	back.loader = newLoader(back)
	if err := layer(back).resume(t.Context()); err != nil {
		t.Fatal(err)
	}
	wantValue(t, "the variant after a snapshot", read(back, "experiment.cta.label"), "Buy now")
	wantValue(t, "the computed entry after a snapshot", read(back, "app.wide"), true)

	// Who was drawn once stays, whatever the weights are now.
	moved := given()
	moved.Experiments[0].Variants = []controldoc.AllocationVariant{arm("control", 10000, true), arm("bold", 0, false)}
	wantValue(t, "a variant drawn before", read(open(moved), "experiment.cta"), "bold")
	moved.Experiments[0].Variants = moved.Experiments[0].Variants[:1]
	wantValue(t, "a variant that is gone", read(open(moved), "experiment.cta"), "control")

	for name, change := range map[string]func(o *Rollouts){
		"no consent":         func(o *Rollouts) { o.Consent = false },
		"the global holdout": func(o *Rollouts) { o.Holdout = &controldoc.Holdout{BasisPoints: 10000, Salt: "h"} },
		"not started":        func(o *Rollouts) { o.Experiments[0].StartsAt = testHost{}.Now().Add(time.Hour) },
		"ended":              func(o *Rollouts) { o.Experiments[0].EndsAt = testHost{}.Now() },
	} {
		o := given()
		change(o)
		t.Log(name)
		wantValue(t, "the variant", read(open(o), "experiment.cta"), "control")
	}
	wantValue(t, "a default", read(open(nil), "experiment.cta"), "control")
	store.err = errors.New("SECRET")
	s = open(given())
	wantValue(t, "the variant without a store", read(s, "experiment.cta"), "bold")
	wantCode(t, s.takeProblems()[0], plxerr.StateStoreUnavailable)
	s.parts[rolloutsPart] = json.RawMessage(`{"v": 99}`)
	if err := s.resumeRollouts(); err == nil {
		t.Error("another version of the draws is read")
	}
}

// Verifies: CHN-023.
// The variants of an experiment come out of the bundle with all their props.
func TestArms_CHN_023(t *testing.T) {
	t.Parallel()
	r := openProject(t, readTestProject(t, "experiments"))
	arms := r.app.arms["ctaLabel"]
	wantValue(t, "bold", arms["bold"], pxl.Map{"label": "Buy now"})
	wantValue(t, "short", arms["short"], pxl.Map{"label": "Go"})
	if used := r.experiments(); !used["heroLayout"] || !used["ctaLabel"] || len(used) != 2 {
		t.Errorf("the release shows %v", used)
	}
}
