// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package link

import (
	"encoding/json"
	"strings"
	"testing"
)

// Verifies: USSD-021.
func TestDecode_USSD_021(t *testing.T) {
	t.Parallel()
	const s = `"v":1,"session":"gws_0123456789abcdefghijkl","sequence":1,"at":"2026-12-31T12:00:00Z"`
	begin := `{` + s + `,"kind":"begin","msisdn":"+251911223344","shortCode":"847","start":"a.b.c"}`
	for name, c := range map[string]struct {
		text string
		ok   bool
	}{
		"begin":                    {begin, true},
		"a reply":                  {`{` + s + `,"kind":"continue","text":"1"}`, true},
		"an empty reply":           {`{` + s + `,"kind":"continue"}`, true},
		"a secret":                 {`{` + s + `,"kind":"secret","sealed":{"envelope":"{}","statement":"a.b.c"}}`, true},
		"the end":                  {`{` + s + `,"kind":"end"}`, true},
		"no statement":             {strings.Replace(begin, `,"start":"a.b.c"`, "", 1), false},
		"no number":                {strings.Replace(begin, `"msisdn":"+251911223344",`, "", 1), false},
		"a secret beside its text": {`{` + s + `,"kind":"secret","text":"1234","sealed":{"envelope":"{}","statement":"a.b.c"}}`, false},
		"a secret in a reply":      {`{` + s + `,"kind":"continue","sealed":{"envelope":"{}","statement":"a.b.c"}}`, false},
		"a secret without one":     {`{` + s + `,"kind":"secret"}`, false},
		"text at the end":          {`{` + s + `,"kind":"end","text":"1234"}`, false},
		"an unknown member":        {`{` + s + `,"kind":"continue","pin":"1234"}`, false},
		"an unknown kind":          {`{` + s + `,"kind":"pin"}`, false},
		"another version":          {strings.Replace(begin, `"v":1`, `"v":2`, 1), false},
		"a session to guess":       {`{"v":1,"session":"12","sequence":1,"at":"2026-12-31T12:00:00Z","kind":"end"}`, false},
		"two messages":             {`{` + s + `,"kind":"end"}{}`, false},
		"too large":                {`{` + s + `,"kind":"continue","text":"` + strings.Repeat("1", MaxBytes) + `"}`, false},
	} {
		var e Event
		if err := Decode(strings.NewReader(c.text), &e); (err == nil) != c.ok {
			t.Errorf("%s: %v", name, err)
		}
	}
	step := &Step{Content: "{}", Language: "en", Release: "sha256:00", Challenge: "c", Nonce: "n"}
	for name, c := range map[string]struct {
		r  Reply
		ok bool
	}{
		"a page":                {Reply{V: 1, Text: "Hello"}, true},
		"a secret":              {Reply{V: 1, Text: "Enter", Step: step}, true},
		"a secret at the end":   {Reply{V: 1, Text: "Enter", End: true, Step: step}, false},
		"a secret without text": {Reply{V: 1, Step: step}, false},
		"half a step":           {Reply{V: 1, Text: "Enter", Step: &Step{Content: "{}"}}, false},
	} {
		raw, err := json.Marshal(c.r)
		if err != nil {
			t.Fatal(err)
		}
		var r Reply
		if err := Decode(strings.NewReader(string(raw)), &r); (err == nil) != c.ok {
			t.Errorf("%s: %v", name, err)
		}
	}
}
