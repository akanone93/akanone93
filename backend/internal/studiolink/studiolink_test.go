// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package studiolink_test

import (
	"encoding/json"
	"os"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/studiolink"
)

// examples is schema/testdata/studio-links/links.json, which Studio's router
// test reads too.
type examples struct {
	Cases []struct {
		Kind        string `json:"kind"`
		Org         string `json:"org"`
		Request     string `json:"request"`
		App         string `json:"app"`
		Sequence    int64  `json:"sequence"`
		Environment string `json:"environment"`
		Function    string `json:"function"`
		Link        string `json:"link"`
	} `json:"cases"`
}

func TestLinksAreTheOnesStudioRoutes(t *testing.T) {
	raw, err := os.ReadFile("../../../schema/testdata/studio-links/links.json")
	if err != nil {
		t.Fatal(err)
	}
	var ex examples
	if err := json.Unmarshal(raw, &ex); err != nil {
		t.Fatal(err)
	}
	kinds := map[string]bool{}
	for _, c := range ex.Cases {
		var got string
		switch c.Kind {
		case "approvalRequest":
			got = studiolink.ApprovalRequest(c.Org, c.Request)
		case "breakGlass":
			got = studiolink.BreakGlass(c.Org)
		case "release":
			got = studiolink.Release(c.Org, c.App, c.Sequence, c.Environment)
		case "function":
			got = studiolink.Function(c.Org, c.App, c.Function)
		default:
			t.Fatalf("an example of an unknown kind %q", c.Kind)
		}
		if got != c.Link {
			t.Errorf("%s: built %q, Studio's example is %q", c.Kind, got, c.Link)
		}
		kinds[c.Kind] = true
	}
	if len(kinds) != 4 {
		t.Errorf("the examples cover %d of the 4 kinds of link", len(kinds))
	}
}

func TestIdentifiersAreEscaped(t *testing.T) {
	if got := studiolink.Function("o", "a", "x/../y"); got != "/o/o/apps/a/functions/x%2F..%2Fy" {
		t.Errorf("a name with a slash stays one segment: got %q", got)
	}
	if got := studiolink.Release("o", "a", 3, "a&b"); got != "/o/o/apps/a/releases/3?env=a%26b" {
		t.Errorf("an environment key is a query value: got %q", got)
	}
}
