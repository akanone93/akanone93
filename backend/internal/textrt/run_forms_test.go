// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// Verifies: STA-020, STA-021, ACT-010.
func TestFormsAreSubmitted_STA_020(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		flows: map[string]string{
			"taken": `{"output": "string?", "steps": [
				{"id": "a", "action": "condition", "input": {"when": {"$expr": "event == \"bob\""}}, "branches": {"then": "b", "else": "c"}},
				{"id": "b", "action": "stop", "input": {"result": "Bob is taken"}},
				{"id": "c", "action": "condition", "input": {"when": {"$expr": "event == \"eve\""}}, "branches": {"then": "d"}},
				{"id": "d", "action": "stop", "input": {"error": "down"}}]}`,
		},
		home: `{"forms": [{"id": "01f0c450-6c00-7000-8000-000000000950", "name": "account", "fields": [
			{"name": "owner", "type": "string", "initial": "", "validators": [{"kind": "async", ` + graphRef("taken")[1:] + `]},
			{"name": "pin", "type": "string", "initial": "", "sensitive": true}]}]}`,
		buttons: map[string]string{
			"submit": steps(step("a", "submitForm", `{"form": "account"}`, `"next": "b"`, `"onError": "c"`),
				say("b", `"sent " + page.account.status + " "`), say("c", `steps.a.error.message + " "`)),
			"branch": steps(step("a", "submitForm", `{"form": "account"}`, `"branches": {"invalid": "b"}`), say("b", `"invalid "`)),
			"check":  steps(step("a", "validateForm", `{"form": "account"}`, `"branches": {"valid": "b", "invalid": "c"}`), say("b", `"valid "`), say("c", `"wrong "`)),
			"broken": steps(step("a", "submitForm", `{"form": "account"}`, `"next": "b"`), step("b", "stop", `{"error": "refused"}`)),
			"reset":  steps(step("a", "resetForm", `{"form": "account"}`)),
		},
	})
	st.s.validate = func(_ evalEnv, _ *formModel, state pxl.Map) pxl.Map {
		state[formErrors], state[formValid] = pxl.Map{}, true
		return state
	}
	home := st.s.top().state
	form := func(name string) pxl.Value { return home.values["account"].(pxl.Map)[name] }
	set := func(v string) {
		t.Helper()
		if err := home.view().write("page.account.values.owner", v, false); err != nil {
			t.Fatal(err)
		}
	}
	st.press("submit")
	st.wantLog("sent submitting ")
	if form(formStatus) != formSucceeded {
		t.Errorf("the form is %v", form(formStatus))
	}
	set("bob")
	st.press("submit")
	st.press("branch")
	st.press("check")
	st.wantLog("sent submitting form account is invalid: owner invalid wrong ")
	if got := form(formErrors).(pxl.Map)["owner"]; got != "Bob is taken" || form(formValid) != false {
		t.Errorf("the field says %v", got)
	}
	if form(formTouched).(pxl.Map)["owner"] != true {
		t.Error("the field is not touched")
	}
	st.wantProblems()
	// A validator that cannot decide refuses: nothing unchecked is sent.
	set("eve")
	st.press("check")
	if got := form(formErrors).(pxl.Map)["owner"]; got != "Could not be checked" {
		t.Errorf("the field says %v", got)
	}
	st.wantProblems(plxerr.ActionCustomError, plxerr.FormAsyncValidatorFailed)
	set("ann")
	st.press("broken")
	if form(formStatus) != formFailed {
		t.Errorf("the form is %v", form(formStatus))
	}
	st.wantProblems(plxerr.ActionCustomError)
	st.press("reset")
	if form(formValues).(pxl.Map)["owner"] != "" || form(formStatus) != formIdle {
		t.Errorf("the form is %v", home.values["account"])
	}
}

// Verifies: STA-021.
func TestAValidatorsMessage_STA_021(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{})
	home := st.s.top().state
	ref := formRef{scope: home, form: home.form("send")}
	for want, v := range map[string]*validatorModel{
		"Invalid": {}, "Own words": {message: "Own words"}, "Translated": {message: "no", translated: &valueModel{literal: "Translated"}},
	} {
		if got := st.r.refusal(ref, v, textInvalid); got != want {
			t.Errorf("the field says %q, want %q", got, want)
		}
	}
	missing := formRef{scope: home, form: &formModel{name: "gone"}}
	missing.ended(true) // A form that is gone has no status.
}

// Verifies: CHN-004, A11Y-004.
func TestMessagesAreLinesOfTheScreen_CHN_004(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "showSnackbar", `{"message": "Saved", "actionLabel": "Undo"}`, `"branches": {"action": "x"}`, `"next": "b"`),
			step("b", "showToast", `{"message": "Saved"}`, `"next": "c"`), step("c", "announce", `{"message": {"$expr": "page.label"}}`, `"next": "d"`),
			step("d", "showToast", `{"message": {"$expr": "app.token + \"secret\""}}`), say("x", `"never"`)),
	}})
	st.press("go")
	if got := st.notices(); !slices.Equal(got, []string{"Saved", "a", "secret"}) {
		t.Errorf("the person reads %q", got)
	}
	st.wantLog("")
	st.move()
	if got := st.notices(); !slices.Equal(got, []string{"Saved", "a"}) {
		t.Errorf("after the snapshot the person reads %q: a sensitive line was stored", got)
	}
}

// Verifies: ANL-001, ANL-003, CHN-022.
func TestEventsLeaveOutSensitiveValues_ANL_003(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go":    steps(step("a", "trackEvent", `{"name": "paid", "props": {"count": 3, "label": {"$expr": "page.label"}}}`)),
		"mixed": steps(step("a", "trackEvent", `{"name": "paid", "props": {"count": 3, "label": {"$expr": "page.label"}}}`)),
		"plain": steps(step("a", "trackEvent", `{"name": "seen"}`)),
	}})
	st.press("go")
	st.press("plain")
	if err := st.s.top().state.view().write("page.label", "s3cret", true); err != nil {
		t.Fatal(err)
	}
	st.press("mixed")
	want := []Event{
		{Name: "custom", Plugin: "notes", Page: "home", Attributes: map[string]string{"name": "paid", "props.count": "3", "props.label": "a"}},
		{Name: "custom", Plugin: "notes", Page: "home", Attributes: map[string]string{"name": "seen"}},
		{Name: "custom", Plugin: "notes", Page: "home", Attributes: map[string]string{"name": "paid", "props.count": "3"}},
	}
	if len(st.host.events) != len(want) {
		t.Fatalf("%d events", len(st.host.events))
	}
	for i, e := range st.host.events {
		if e.Name != want[i].Name || e.Plugin != want[i].Plugin || e.Page != want[i].Page || !maps.Equal(e.Attributes, want[i].Attributes) {
			t.Errorf("the event is %+v, want %+v", e, want[i])
		}
	}
	if !secretEntry(evalEnv{}, &valueModel{}, "x") {
		t.Error("a field nobody wrote down counts as harmless")
	}
}

// The runtime's own lines are the device's.
//
// Verifies: I18N-004, ACT-020.
func TestTheRuntimesLinesAreTheDevices_ACT_020(t *testing.T) {
	t.Parallel()
	keys := map[ownText]string{
		textError: "plux.action.error", textNetwork: "plux.action.network", textPermission: "plux.action.permission", textTimeout: "plux.action.timeout",
		textInvalid: "plux.validation.invalid", textUnchecked: "plux.validation.unchecked",
	}
	for language, texts := range ownTexts {
		data, err := os.ReadFile(filepath.Join("..", "..", "..", "schema", "l10n", "plux", language+".json"))
		if err != nil {
			t.Fatal(err)
		}
		var all map[string]json.RawMessage
		if err := json.Unmarshal(data, &all); err != nil {
			t.Fatal(err)
		}
		if len(texts) != len(keys) {
			t.Errorf("%s has %d lines", language, len(texts))
		}
		for k, key := range keys {
			var want string
			if err := json.Unmarshal(all[key], &want); err != nil || texts[k] != want {
				t.Errorf("%s %s is %q, want %q", language, key, texts[k], want)
			}
		}
	}
	s := newStage(t, graphs{}).s
	for kind, want := range map[string]ownText{"permission": textPermission, "timeout": textTimeout, "network": textNetwork, "custom": textError} {
		if got := s.runtimeText(errorKinds[kind]); got != ownTexts["en"][want] {
			t.Errorf("%s says %q", kind, got)
		}
	}
	s.locale.tag = "fr-FR"
	if got := s.ownText(textError); got != ownTexts["en"][textError] {
		t.Errorf("a language without lines says %q", got)
	}
}
