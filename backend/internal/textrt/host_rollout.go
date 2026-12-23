// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"maps"
	"math"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/pxl"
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
		if text := flagFor(f, r.Facts); json.Valid([]byte(text)) {
			saved.Flags[f.Key] = json.RawMessage(text)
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
	s.flags, s.experiments = flags, experiments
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
	if !r.Consent || !scheduled(e, s.host.Now()) {
		return ""
	}
	if r.Holdout != nil && bucketOf(r.Holdout.Salt, s.subject) < int(r.Holdout.BasisPoints) {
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
	drawn := draw(e, s.subject, r.Facts)
	if drawn != "" && err == nil {
		err = st.change(ctx, collection, key, 1, func(Record) (json.RawMessage, error) { return plainJSON(drawn), nil })
	}
	if err != nil {
		s.report(storeUnavailable(err)) // The same draw follows from the subject.
	}
	return drawn
}

func scheduled(e controldoc.Allocation, now time.Time) bool {
	return (e.StartsAt.IsZero() || !now.Before(e.StartsAt)) && (e.EndsAt.IsZero() || now.Before(e.EndsAt))
}

// bucketOf places a subject in one of controldoc.BucketCount buckets. It is
// rollout.Bucket, which this package cannot import: that package reaches the
// database (CHN-028). A test holds the two together.
func bucketOf(salt, subject string) int {
	sum := sha256.Sum256([]byte(salt + subject))
	return int(binary.BigEndian.Uint64(sum[:8]) % controldoc.BucketCount) //nolint:gosec // Less than BucketCount.
}

// draw places a subject in an experiment (ABT-004): the segment, the range
// in the layer, the experiment's own holdout, then the weights.
func draw(e controldoc.Allocation, subject string, facts map[string]any) string {
	if e.Segment != nil && !matchesRule(*e.Segment, facts) {
		return ""
	}
	if e.Layer != "" {
		if b := bucketOf(e.Layer, subject); b < int(e.LayerStart) || b >= int(e.LayerEnd) {
			return ""
		}
	}
	if bucketOf(e.Salt+":holdout", subject) < int(e.HoldoutBP) {
		for _, v := range e.Variants {
			if v.Control {
				return v.Name
			}
		}
		return ""
	}
	at, upTo := bucketOf(e.Salt, subject), 0
	for _, v := range e.Variants {
		upTo += int(v.WeightBP)
		if at < upTo {
			return v.Name
		}
	}
	return ""
}

// flagFor is the value of the first segment the facts match, else the
// default, as JSON.
func flagFor(f controldoc.FlagValue, facts map[string]any) string {
	for _, x := range f.Segments {
		if matchesRule(x.Rule, facts) {
			return x.Value
		}
	}
	return f.Default
}

// matchesRule evaluates a targeting rule (REL-051) as a device does.
func matchesRule(r controldoc.Rule, facts map[string]any) bool {
	matches := func(x controldoc.Rule) bool { return matchesRule(x, facts) }
	switch {
	case len(r.All) > 0:
		return !slices.ContainsFunc(r.All, func(x controldoc.Rule) bool { return !matches(x) })
	case len(r.Any) > 0:
		return slices.ContainsFunc(r.Any, matches)
	}
	fact := facts[r.Attribute]
	if fact == nil || len(r.Values) == 0 {
		return false
	}
	equal := func(text string) bool {
		c, ok := compareFacts(fact, operand(r.ValueType, text))
		return ok && c == 0
	}
	switch r.Operator {
	case controldoc.OpIn:
		return slices.ContainsFunc(r.Values, equal)
	case controldoc.OpNotIn:
		return !slices.ContainsFunc(r.Values, equal)
	default:
		c, ok := compareFacts(fact, operand(r.ValueType, r.Values[0]))
		return ok && holds(r.Operator, c)
	}
}

func holds(op controldoc.RuleOperator, c int) bool {
	switch op {
	case controldoc.OpEq:
		return c == 0
	case controldoc.OpNeq:
		return c != 0
	case controldoc.OpLt:
		return c < 0
	case controldoc.OpLte:
		return c <= 0
	case controldoc.OpGt:
		return c > 0
	case controldoc.OpGte:
		return c >= 0
	default:
		return false
	}
}

// operand gives the value of a rule its type.
func operand(t controldoc.ValueType, text string) any {
	switch t {
	case controldoc.ValueNumber:
		if f, err := strconv.ParseFloat(text, 64); err == nil {
			return f
		}
	case controldoc.ValueBool:
		return text == "true"
	case controldoc.ValueString:
	}
	return text
}

var (
	dottedVersion = regexp.MustCompile(`^[0-9]+(\.[0-9]+)*$`)
	decimalText   = regexp.MustCompile(`^-?[0-9]+(\.[0-9]+)?$`)
)

// compareFacts orders two values: as versions when both are written so
// (1.10 comes after 1.9), else as numbers, else as texts. Values without an
// order fail every test.
func compareFacts(a, b any) (int, bool) {
	x, aText := a.(string)
	y, bText := b.(string)
	if aText && bText && dottedVersion.MatchString(x) && dottedVersion.MatchString(y) {
		return compareVersions(x, y), true
	}
	f, aNumber := numeric(a)
	g, bNumber := numeric(b)
	switch {
	case aNumber && bNumber:
		return cmp.Compare(f, g), true
	case aText && bText:
		return strings.Compare(x, y), true
	default:
		return 0, a == b
	}
}

func numeric(v any) (float64, bool) {
	switch x := v.(type) {
	case float64:
		return x, true
	case string:
		if decimalText.MatchString(x) {
			f, err := strconv.ParseFloat(x, 64)
			return f, err == nil
		}
	}
	return 0, false
}

func compareVersions(a, b string) int {
	x, y := strings.Split(a, "."), strings.Split(b, ".")
	for i := range max(len(x), len(y)) {
		if c := cmp.Compare(versionPart(x, i), versionPart(y, i)); c != 0 {
			return c
		}
	}
	return 0
}

// versionPart is a number of a version; one too large counts as the largest.
func versionPart(parts []string, i int) int64 {
	if i >= len(parts) {
		return 0
	}
	n, err := strconv.ParseInt(parts[i], 10, 64)
	if err != nil {
		return math.MaxInt64
	}
	return n
}
