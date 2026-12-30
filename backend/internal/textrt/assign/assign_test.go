// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package assign_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/rollout"
	"github.com/nightCode42/plux3/backend/internal/textrt/assign"
)

// read reads a file of the shared vectors.
func read[T any](t testing.TB, name string) T {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "schema", "testdata", "assign", name))
	if err != nil {
		t.Fatal(err)
	}
	var out T
	if err := json.Unmarshal(data, &out); err != nil {
		t.Fatal(err)
	}
	return out
}

type ruleVectors struct {
	Facts map[string]any `json:"facts"`
	Rules []struct {
		Name    string          `json:"name"`
		Rule    controldoc.Rule `json:"rule"`
		Matches bool            `json:"matches"`
	} `json:"rules"`
}

// Verifies: CHN-023, REL-050.
// A text session is placed in the same bucket as a device of the subject.
func TestBuckets_CHN_023(t *testing.T) {
	t.Parallel()
	vectors := read[struct {
		Buckets []struct {
			Salt, Subject string
			Bucket        int
		}
	}](t, "buckets.json")
	if len(vectors.Buckets) == 0 {
		t.Fatal("there are no vectors")
	}
	for _, v := range vectors.Buckets {
		if got := assign.Bucket(v.Salt, v.Subject); got != v.Bucket {
			t.Errorf("%q under %q is in bucket %d, want %d", v.Subject, v.Salt, got, v.Bucket)
		}
	}
	for i := range 200 {
		salt, subject := fmt.Sprint("salt-", i%7), fmt.Sprint("user:", i)
		if got, want := assign.Bucket(salt, subject), rollout.Bucket([]byte(salt), subject); got != want {
			t.Fatalf("%s is in bucket %d, and in %d for a rollout", subject, got, want)
		}
	}
	if controldoc.BucketCount != rollout.Buckets {
		t.Error("the number of buckets differs")
	}
}

// Verifies: CHN-023, REL-051.
// Targeting compares as a device does: versions, numbers, texts, and nothing
// that has no order.
func TestRules_CHN_023(t *testing.T) {
	t.Parallel()
	vectors := read[ruleVectors](t, "rules.json")
	for _, v := range vectors.Rules {
		if got := assign.Matches(v.Rule, vectors.Facts); got != v.Matches {
			t.Errorf("%s: %v, want %v", v.Name, got, v.Matches)
		}
	}
	tier := controldoc.Rule{Attribute: "tier", Operator: controldoc.OpEq, ValueType: controldoc.ValueString, Values: []string{"gold"}}
	deep := tier
	for range controldoc.MaxRuleDepth + 1 {
		deep = controldoc.Rule{All: []controldoc.Rule{deep}}
	}
	two, like, untyped := tier, tier, tier
	two.Values, like.Operator, untyped.ValueType = []string{"gold", "x"}, "like", ""
	for name, rule := range map[string]controldoc.Rule{
		"nothing": {}, "no operand": {Attribute: "tier", Operator: controldoc.OpEq, ValueType: controldoc.ValueString},
		"two operands": two, "an unknown operator": like, "no type": untyped, "too many levels": deep,
	} {
		if assign.Matches(rule, vectors.Facts) {
			t.Errorf("%s matches", name)
		}
	}
}

// Verifies: CHN-023, ABT-002, ABT-004.
// The variant follows from the subject alone, as on a device.
func TestVariants_CHN_023(t *testing.T) {
	t.Parallel()
	facts := read[ruleVectors](t, "rules.json").Facts
	vectors := read[struct {
		Experiments []struct {
			Name       string                `json:"name"`
			Experiment controldoc.Allocation `json:"experiment"`
			Variants   map[string]*string    `json:"variants"`
		} `json:"experiments"`
	}](t, "variants.json")
	for _, v := range vectors.Experiments {
		for subject, want := range v.Variants {
			name := ""
			if want != nil {
				name = *want
			}
			if got := assign.Variant(v.Experiment, subject, facts); got != name {
				t.Errorf("%s: %s is drawn into %q, want %q", v.Name, subject, got, name)
			}
		}
	}
	control := controldoc.AllocationVariant{Name: "control", Control: true, WeightBP: controldoc.BucketCount}
	for name, e := range map[string]controldoc.Allocation{
		"no control":          {Salt: "s", Variants: []controldoc.AllocationVariant{{Name: "a", WeightBP: controldoc.BucketCount}}},
		"two controls":        {Salt: "s", Variants: []controldoc.AllocationVariant{control, control}},
		"a range upside down": {Salt: "s", Variants: []controldoc.AllocationVariant{control}, Layer: "l", LayerStart: 2, LayerEnd: 1},
	} {
		if assign.Runnable(e) || assign.Variant(e, "user:1", nil) != "" {
			t.Errorf("an experiment with %s runs", name)
		}
	}
}

// Verifies: CHN-023, ABT-006.
func TestFlags_CHN_023(t *testing.T) {
	t.Parallel()
	facts := read[ruleVectors](t, "rules.json").Facts
	vectors := read[struct {
		Flags []struct {
			Name  string               `json:"name"`
			Flag  controldoc.FlagValue `json:"flag"`
			Value *string              `json:"value"`
		} `json:"flags"`
	}](t, "flags.json")
	for _, v := range vectors.Flags {
		got, ok := assign.Flag(v.Flag, facts)
		if ok != (v.Value != nil) || (ok && string(got) != *v.Value) {
			t.Errorf("%s: %s, %v", v.Name, got, ok)
		}
	}
	if _, ok := assign.Flag(controldoc.FlagValue{Type: "list", Default: "[]"}, nil); ok {
		t.Error("a flag of an unknown type has a value")
	}
}

func TestScheduleAndHoldout(t *testing.T) {
	t.Parallel()
	now := time.Date(2026, 3, 14, 9, 30, 0, 0, time.UTC)
	for name, tc := range map[string]struct {
		starts, ends time.Time
		want         bool
	}{
		"always": {want: true}, "from now": {starts: now, want: true}, "from later": {starts: now.Add(time.Second)},
		"until now": {ends: now}, "until later": {ends: now.Add(time.Second), want: true},
	} {
		if got := assign.Scheduled(controldoc.Allocation{StartsAt: tc.starts, EndsAt: tc.ends}, now); got != tc.want {
			t.Errorf("%s: %v", name, got)
		}
	}
	if assign.HeldOut(nil, "user:1") || assign.HeldOut(&controldoc.Holdout{Salt: "h"}, "user:1") || !assign.HeldOut(&controldoc.Holdout{Salt: "h", BasisPoints: controldoc.BucketCount}, "user:1") {
		t.Error("the holdout holds somebody else out")
	}
}
