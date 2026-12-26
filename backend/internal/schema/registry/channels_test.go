// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package registry

import (
	"path/filepath"
	"testing"
)

// Verifies: CHN-002, CHN-003.
// Every widget and action has a class on every text channel; a blocked one
// says why, a mapped one names its equivalent, and an unknown channel runs
// nothing.
func TestEveryElementHasAClass_CHN_002(t *testing.T) {
	check := func(name string, on func(string) ChannelClass) {
		for _, ch := range Channels() {
			c := on(ch.Key)
			switch {
			case c.Class < ClassNative || c.Class > ClassBlocked:
				t.Errorf("%s has no class on %s", name, ch.Key)
			case c.Class == ClassBlocked && c.Reason == "":
				t.Errorf("%s is blocked on %s without a reason", name, ch.Key)
			case c.Class == ClassMapped && c.Mapping == "":
				t.Errorf("%s is mapped on %s to nothing", name, ch.Key)
			}
		}
		if c := on("telegraph"); c.Class != ClassBlocked {
			t.Errorf("%s runs on an unknown channel: %+v", name, c)
		}
	}
	for _, w := range Widgets() {
		check(w.Type, w.On)
	}
	for _, a := range Actions() {
		check(a.Name, a.On)
	}
}

// Verifies: CHN-002, USSD-015.
// The USSD channel has the encodings and controls the renderer relies on,
// and its file follows its schema.
func TestUSSDChannel_USSD_015(t *testing.T) {
	ch, ok := LookupChannel(ChannelUSSD)
	if !ok || ch.ID != 1 {
		t.Fatalf("LookupChannel(ussd) = %+v, %v", ch, ok)
	}
	keys := map[string]string{}
	for _, c := range ch.Controls {
		keys[c.Name] = c.Key
		if c.Label["en"] == "" {
			t.Errorf("control %s has no English label", c.Name)
		}
	}
	if keys["more"] != "98" || keys["back"] != "0" {
		t.Errorf("controls = %v", keys)
	}
	doc := readJSON(t, filepath.Join(root, "schema", "channels", "ussd.json"))
	if err := compileRegistrySchemas(t)["channel"].Validate(doc); err != nil {
		t.Errorf("schema/channels/ussd.json: %v", err)
	}
}
