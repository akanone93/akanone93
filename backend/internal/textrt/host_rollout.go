// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"math"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	draw "github.com/nightCode42/plux3/backend/internal/textrt/assign"
)

// Rollouts are the flags and experiments that run in the environment now, as
// the control document gives them to a device (REL-051, ABT-001).
type Rollouts struct {
	Flags       []controldoc.FlagValue
	Experiments []controldoc.Allocation
	Holdout     *controldoc.Holdout
	// Consent says that the person takes part in experiments; without it
	// everyone sees the control.
	Consent bool
	// Facts are what targeting rules compare, by attribute: a string, a
	// float64 or a bool. A rule on an attribute that is not here never
	// matches.
	Facts map[string]any
}

// rolloutsPart is the name of the draws in a snapshot.
const rolloutsPart = "rollouts"

// savedRollouts are the values a session shows. They are kept for its whole
// length: a menu must not change between two of its screens.
type savedRollouts struct {
	Version  int                        `json:"v"`
	Flags    map[string]json.RawMessage `json:"flags,omitempty"`
	Variants map[string]string          `json:"variants,omitempty"`
}

// arms reads the props of the variants of an experiment.
func (t table) arms(e *fbs.ExperimentDefaults) map[string]pxl.Map {
	defaults, changed := pxl.Map{}, map[string]pxl.Map{}
	for _, p := range items(e.PropsLength(), e.Props) {
		name := string(p.Name())
		defaults[name] = t.constant(p.Value(nil))
		for _, v := range items(p.VariantsLength(), p.Variants) {
			variant := string(v.Variant())
			if changed[variant] == nil {
				changed[variant] = pxl.Map{}
			}
			changed[variant][name] = t.constant(v.Value(nil))
		}
	}
	return armProps(defaults, changed)
}

// armProps gives all props of each variant. A variant that changes none is
// not in the bundle and shows the defaults.
func armProps(defaults pxl.Map, changed map[string]pxl.Map) map[string]pxl.Map {
	out := make(map[string]pxl.Map, len(changed))
	for variant, props := range changed {
		all := maps.Clone(defaults)
		maps.Copy(all, props)
		out[variant] = all
	}
	return out
}

// assign gives the flags and experiments of a session the values that hold
// for its subject (CHN-023), drawn as a device draws them. Without rollouts
// the defaults of the release stand. The executor calls it once, before the
// first page opens.
func assign(ctx context.Context, s *Session) error {
	r := s.rollouts
	if r == nil {
		return nil
	}
	saved := savedRollouts{Version: snapshotVersion, Flags: map[string]json.RawMessage{}, Variants: map[string]string{}}
	for _, f := range r.Flags {
		if _, declared := s.rel.app.flags[f.Key]; !declared {
			continue
		}
		if v, ok := draw.Flag(f, r.Facts); ok {
			saved.Flags[f.Key] = v
		}
	}
	used := s.rel.experiments()
	for _, e := range r.Experiments {
		if !used[e.Key] {
			continue
		}
		if v := s.variantOf(ctx, r, e); v != "" {
			saved.Variants[e.Key] = v
		}
	}
	data, err := json.Marshal(saved)
	if err != nil {
		return fmt.Errorf("textrt: encode the rollouts: %w", err)
	}
	s.parts[rolloutsPart] = data
	s.applyRollouts(saved)
	return nil
}

// experiments names the experiments the release shows: those an expression
// reads, and those a node has variants for.
func (r *Release) experiments() map[string]bool {
	out := map[string]bool{}
	for key := range r.app.arms {
		out[key] = true
	}
	note := func(nodes []*nodeModel) {
		for _, n := range nodes {
			if n.experiment != "" {
				out[n.experiment] = true
			}
		}
	}
	shared := []map[string]*componentModel{r.app.components}
	for _, p := range r.plugins {
		shared = append(shared, p.components)
		for _, page := range p.pages {
			note(page.nodes)
		}
	}
	for _, components := range shared {
		for _, c := range components {
			note(c.nodes)
		}
	}
	return out
}

// resumeRollouts shows the values of a restored snapshot again.
func (s *Session) resumeRollouts() error {
	raw, ok := s.parts[rolloutsPart]
	if !ok {
		return nil
	}
	var saved savedRollouts
	if decodeNumbers(raw, &saved) != nil || saved.Version != snapshotVersion {
		return errSnapshot("its rollouts are not readable")
	}
	s.applyRollouts(saved)
	return nil
}

// applyRollouts makes the roots `flags` and `experiment`. Only flags the
// release declares are set, and one of another type than its default keeps
// the default, as on a device.
func (s *Session) applyRollouts(saved savedRollouts) {
	flags, experiments := maps.Clone(s.rel.app.flags), maps.Clone(s.rel.app.experiments)
	for key, fallback := range flags {
		raw, ok := saved.Flags[key]
		if !ok {
			continue
		}
		if v, ok := readJSON(raw); ok {
			if typed, fits := coerceFlag(untypedJSON(v), fallback); fits {
				flags[key] = typed
			}
		}
	}
	for key, variant := range saved.Variants {
		experiments[key] = variant
		for prop, v := range s.rel.app.arms[key][variant] {
			experiments[key+"."+prop] = v
		}
	}
	s.flags, s.experiments, s.enrolled = flags, experiments, saved.Variants
	s.app.refresh()
}

func coerceFlag(v, fallback pxl.Value) (pxl.Value, bool) {
	switch fallback.(type) {
	case nil:
		return v, true
	case float64:
		if n, ok := v.(int64); ok {
			return float64(n), true
		}
	case int64:
		if f, ok := v.(float64); ok && f == math.Trunc(f) && math.Abs(f) < math.MaxInt64 {
			return int64(f), true
		}
	}
	return v, fmt.Sprintf("%T", v) == fmt.Sprintf("%T", fallback)
}

// variantOf is the variant of an experiment for the subject, or empty for
// the control. A subject keeps the variant of the first draw while the
// experiment has it: changing weights moves nobody (ABT-002).
func (s *Session) variantOf(ctx context.Context, r *Rollouts, e controldoc.Allocation) string {
	if !r.Consent || !draw.Runnable(e) || !draw.Scheduled(e, s.host.Now()) || draw.HeldOut(r.Holdout, s.subject) {
		return ""
	}
	const collection = "app/experiments"
	key := e.Key + "/" + e.Salt
	st, err := s.userStore("the experiments")
	if err == nil {
		var kept Record
		if kept, err = st.get(ctx, collection, key); err == nil && kept.Version > 0 {
			var name string
			if readInto(kept.Value, &name) && slices.ContainsFunc(e.Variants, func(v controldoc.AllocationVariant) bool { return v.Name == name }) {
				return name
			}
		}
	}
	drawn := draw.Variant(e, s.subject, r.Facts)
	if drawn != "" && err == nil {
		err = st.change(ctx, collection, key, 1, func(Record) (json.RawMessage, error) { return plainJSON(drawn), nil })
	}
	if err != nil {
		s.report(storeUnavailable(err)) // The same draw follows from the subject.
	}
	return drawn
}
