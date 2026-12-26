// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package registry

import (
	"strings"
	"testing"
)

const (
	smoke     = "schema/channels/smoke.json"
	boxFile   = "schema/widgets/layer1/Box.json"
	eachFile  = "schema/widgets/layer1/Each.json"
	panelFile = "schema/widgets/layer2/Panel.json"
)

// channelFixture is the fixture with one text channel, on which every
// element has a class.
func channelFixture() map[string]obj {
	f := fixture()
	f[smoke] = obj{
		"$schema": "../json/registry/channel.schema.json",
		"channel": "smoke", "id": 1, "phase": "P17", "title": "Smoke", "description": "Smoke signals.",
		"encodings": []any{obj{"name": "puff", "limit": "smoke.screenChars", "description": "Puffs."}},
		"controls": []any{
			obj{"name": "back", "key": "0", "label": obj{"en": "Back"}, "description": "Goes back."},
			obj{"name": "more", "key": "98", "label": obj{"en": "More"}, "description": "Shows more."},
		},
	}
	f[boxFile]["channels"] = obj{"smoke": obj{"class": "silent"}}
	f[eachFile]["channels"] = obj{"smoke": obj{"class": "native"}}
	f[panelFile]["channels"] = obj{"smoke": obj{"class": "mapped", "mapping": "input", "input": "amount"}}
	f["schema/actions/store.json"]["channels"] = obj{"smoke": obj{"class": "blocked", "reason": "Smoke keeps nothing."}}
	return f
}

// Verifies: CHN-002, CHN-003.
// A descriptor states its class on every registered channel, with exactly
// the fields the class needs.
func TestChannelClasses_CHN_002(t *testing.T) {
	r, err := Load(writeFixture(t, channelFixture()))
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Channels) != 1 || r.Channels[0].Channel != "smoke" || r.Actions[0].Channels["smoke"].Class != ClassBlocked {
		t.Fatalf("channels = %+v, action = %+v", r.Channels, r.Actions[0].Channels)
	}
	class := func(file string, c obj) func(map[string]obj) {
		return func(f map[string]obj) { f[file]["channels"] = obj{"smoke": c} }
	}
	for _, c := range []struct {
		name string
		edit func(map[string]obj)
		want string
	}{
		{"widget without a class", func(f map[string]obj) { delete(f[boxFile], "channels") }, "no class for the channel smoke (CHN-002)"},
		{"action without a class", func(f map[string]obj) { delete(f["schema/actions/store.json"], "channels") }, "no class for the channel smoke (CHN-002)"},
		{"unknown channel", func(f map[string]obj) {
			f[boxFile]["channels"] = obj{"smoke": obj{"class": "silent"}, "drum": obj{"class": "silent"}}
		}, `unknown channel "drum"`},
		{"unknown class", class(boxFile, obj{"class": "loud"}), `unknown class "loud"`},
		{"mapped without a mapping", class(boxFile, obj{"class": "mapped"}), "a mapped element names its mapping"},
		{"unknown mapping", class(boxFile, obj{"class": "mapped", "mapping": "dance"}), `unknown mapping "dance"`},
		{"silent with a mapping", class(boxFile, obj{"class": "silent", "mapping": "text"}), "a silent element has no mapping"},
		{"input without its kind", class(boxFile, obj{"class": "mapped", "mapping": "input"}), "input names the kind"},
		{"kind without an input", class(boxFile, obj{"class": "native", "mapping": "text", "input": "date"}), "input names the kind"},
		{"unknown kind", class(boxFile, obj{"class": "native", "mapping": "input", "input": "mood"}), `unknown input "mood"`},
		{"blocked without a reason", class(boxFile, obj{"class": "blocked"}), "a blocked element, and only one, has a reason"},
		{"reason on a native element", class(boxFile, obj{"class": "native", "reason": "Why not."}), "a blocked element, and only one, has a reason"},
		{"reason that is no sentence", class(boxFile, obj{"class": "blocked", "reason": "no"}), "must be a sentence"},
		{"controls with one key", func(f map[string]obj) { member(f[smoke], "controls", 1)["key"] = "0" }, "controls back and more share the key 0"},
		{"channel file name", func(f map[string]obj) { f[smoke]["channel"] = "fog" }, "the file must be named after its entry"},
	} {
		t.Run(c.name, func(t *testing.T) {
			f := channelFixture()
			c.edit(f)
			_, err := Load(writeFixture(t, f))
			if err == nil || !strings.Contains(err.Error(), c.want) {
				t.Fatalf("error = %v, want %q", err, c.want)
			}
		})
	}
}
