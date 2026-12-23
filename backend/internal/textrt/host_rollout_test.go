// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/rollout"
)

// Verifies: CHN-023.
// A text session is placed in the same bucket as a device of the subject.
func TestBucket_CHN_023(t *testing.T) {
	t.Parallel()
	for i := range 200 {
		salt, subject := fmt.Sprint("salt-", i%7), fmt.Sprint("user:", i)
		if got, want := bucketOf(salt, subject), rollout.Bucket([]byte(salt), subject); got != want {
			t.Fatalf("%s is in bucket %d, on a device in %d", subject, got, want)
		}
	}
	if controldoc.BucketCount != rollout.Buckets {
		t.Error("the number of buckets differs")
	}
}

func condition(attribute string, op controldoc.RuleOperator, typ controldoc.ValueType, values ...string) controldoc.Rule {
	return controldoc.Rule{Attribute: attribute, Operator: op, ValueType: typ, Values: values}
}

// Verifies: CHN-023.
// Targeting compares as a device does: versions, numbers, texts, and nothing
// that has no order.
func TestMatchesRule_CHN_023(t *testing.T) {
	t.Parallel()
	facts := map[string]any{"version": "1.10", "age": 30.0, "tier": "gold", "beta": true, "code": "7"}
	yes, no := condition("tier", controldoc.OpEq, controldoc.ValueString, "gold"), condition("tier", controldoc.OpEq, controldoc.ValueString, "x")
	for _, tc := range []struct {
		name string
		rule controldoc.Rule
		want bool
	}{
		{"a later version", condition("version", controldoc.OpGt, controldoc.ValueString, "1.9"), true},
		{"a version with more parts", condition("version", controldoc.OpLt, controldoc.ValueString, "1.10.1"), true},
		{"a huge version", condition("version", controldoc.OpLt, controldoc.ValueString, "99999999999999999999"), true},
		{"a number", condition("age", controldoc.OpGte, controldoc.ValueNumber, "30"), true},
		{"a number as a text", condition("code", controldoc.OpLte, controldoc.ValueNumber, "7.5"), true},
		{"a bool", condition("beta", controldoc.OpEq, controldoc.ValueBool, "true"), true},
		{"a bool that differs", condition("beta", controldoc.OpNeq, controldoc.ValueBool, "false"), false},
		{"in", condition("tier", controldoc.OpIn, controldoc.ValueString, "silver", "gold"), true},
		{"not in", condition("tier", controldoc.OpNotIn, controldoc.ValueString, "silver"), true},
		{"not equal", condition("tier", controldoc.OpNeq, controldoc.ValueString, "silver"), true},
		{"a missing fact", condition("gone", controldoc.OpNeq, controldoc.ValueString, "x"), false},
		{"a missing fact not in", condition("gone", controldoc.OpNotIn, controldoc.ValueString, "x"), false},
		{"an unknown operator", condition("tier", "like", controldoc.ValueString, "g"), false},
		{"all", controldoc.Rule{All: []controldoc.Rule{yes, no}}, false},
		{"any", controldoc.Rule{Any: []controldoc.Rule{no, yes}}, true},
		{"nothing", controldoc.Rule{}, false},
	} {
		if got := matchesRule(tc.rule, facts); got != tc.want {
			t.Errorf("%s: %v", tc.name, got)
		}
	}
}

func arm(name string, weight uint32, control bool) controldoc.AllocationVariant {
	return controldoc.AllocationVariant{Name: name, WeightBP: weight, Control: control}
}

func TestDraw(t *testing.T) {
	t.Parallel()
	all := controldoc.Allocation{Key: "e", Salt: "s", Variants: []controldoc.AllocationVariant{arm("control", 0, true), arm("bold", 10000, false)}}
	held, none, elsewhere, targeted := all, all, all, all
	held.HoldoutBP = 10000
	none.Variants = []controldoc.AllocationVariant{arm("bold", 0, false)}
	elsewhere.Layer, elsewhere.LayerStart, elsewhere.LayerEnd = "l", 0, 0
	rule := condition("x", controldoc.OpEq, controldoc.ValueString, "y")
	targeted.Segment = &rule
	inLayer := elsewhere
	inLayer.LayerEnd = 10000
	for name, tc := range map[string]struct {
		e    controldoc.Allocation
		want string
	}{"everyone": {all, "bold"}, "the holdout": {held, "control"}, "no weight": {none, ""}, "outside the layer": {elsewhere, ""}, "in the layer": {inLayer, "bold"}, "another segment": {targeted, ""}} {
		if got := draw(tc.e, "user:1", nil); got != tc.want {
			t.Errorf("%s: %q, want %q", name, got, tc.want)
		}
	}
	shares := map[string]int{}
	half := all
	half.Variants = []controldoc.AllocationVariant{arm("a", 5000, true), arm("b", 5000, false)}
	for i := range 2000 {
		shares[draw(half, fmt.Sprint("user:", i), nil)]++
	}
	if shares["a"] < 850 || shares["b"] < 850 {
		t.Errorf("two halves hold %v", shares)
	}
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
				{Key: "wide", Default: "false", Segments: []controldoc.FlagSegmentValue{{Rule: gold, Value: "true"}}},
				{Key: "share", Default: "1"},
				{Key: "rows", Default: "4.0"},
				{Key: "greeting", Default: "5"},
				{Key: "unknown", Default: "1"},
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
