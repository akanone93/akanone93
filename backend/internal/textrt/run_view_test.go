// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// caller is a person with screens and replies: every reply reaches another
// instance than the last one.
type caller struct {
	*stage
	now screen.Screen
}

func dial(t testing.TB, rel *Release, route string) *caller {
	t.Helper()
	p := &caller{stage: onStage(t, rel, runnerOptions{id: "test", values: true}, route)}
	p.show()
	return p
}

func (p *caller) show() {
	p.t.Helper()
	now, err := p.s.screen()
	if err != nil {
		p.t.Fatal(err)
	}
	p.now = now
	link := p.s.handlers[sendAppLinkAction]
	p.move()
	p.s.handlers[sendAppLinkAction] = link
}

func (p *caller) send(r screen.Reply) screen.Screen {
	p.t.Helper()
	if err := p.s.reply(context.Background(), r); err != nil {
		p.t.Fatal(err)
	}
	p.show()
	return p.now
}

func (p *caller) choose(label string) {
	p.t.Helper()
	if p.now.Prompt != nil {
		for i, c := range p.now.Prompt.Choices {
			if c.Label == label {
				p.send(screen.Reply{Kind: screen.ReplyChoice, Index: i})
				return
			}
		}
	}
	p.t.Fatalf("no option %q on\n%s", label, drawn(p.now))
}

func (p *caller) types(text string) {
	p.t.Helper()
	p.send(screen.Reply{Kind: screen.ReplyText, Text: text})
}

// A form with a secret goes through the view and the runner: the values of
// one screen are there on the next, and the secret in its one call.
//
// Verifies: USSD-015, STA-020, CHN-009.
func TestAFormIsSentFromScreens_USSD_015(t *testing.T) {
	t.Parallel()
	pg := sendPage()
	body := pg.root["children"].(arr)
	call := obj{"action": "kvGet", "id": "call", "input": obj{"key": "x"}, "onSuccess": "say"}
	body[len(body)-1] = w("FilledButton", nil, label("Send"), submitThen(call, says("sent")))
	pg.appChannel = obj{"userData": "plux"}
	p := dial(t, pg.release(t), "detail")
	pin := screen.Reply{Kind: screen.ReplySecret, Text: "7391"}
	wantPrompt(t, p.now, screen.PromptInput, "To")
	p.types("Abebe")
	p.types("a note")
	wantPrompt(t, p.now, screen.PromptSecret, "PIN")
	if s := p.send(screen.Reply{Kind: screen.ReplySecret, Text: "12x"}); s.Error != "Four digits" {
		t.Errorf("error %q for a PIN with a letter", s.Error)
	}
	p.send(pin)
	wantText(t, p.now, "sent|At the end")
	if status := p.s.top().state.formState("send")[formStatus]; status != formSucceeded {
		t.Errorf("the form is %v", status)
	}
	p.choose("Send")
	wantPrompt(t, p.now, screen.PromptSecret, "PIN")
	p.script["x"] = failing(fbs.ErrorKindNetwork, plxerr.DataNetworkFailed)
	p.send(pin)
	wantText(t, p.now, "Check your connection and try again.|Before the PIN|At the end|What you type can be seen on the screen.")
	if status := p.s.top().state.formState("send")[formStatus]; status != formFailed {
		t.Errorf("the form is %v", status)
	}
	p.wantProblems()
	for _, part := range p.s.parts {
		if strings.Contains(string(part), "7391") {
			t.Error("the PIN is in the snapshot")
		}
	}
}

// Verifies: CHN-008.
func TestTheRuntimesOwnPageIsAScreen_CHN_008(t *testing.T) {
	t.Parallel()
	pg := testPage{
		title: "Limits", channels: obj{"ussd": obj{"exclude": true}}, root: column(txt("Never shown")),
		appChannel: obj{"appLink": "https://bank.example/app"}, app: obj{"entryRoute": "next"},
	}
	project := pg.project(t)
	editDoc(t, project, pluginFile, func(doc map[string]any) { doc["entryPage"] = "01f0c450-6c00-7000-8000-000000000900" })
	src := compile(t, project)
	rel, err := Open(src, Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	p := dial(t, rel, "next")
	wantText(t, p.now, "You are here")
	open := func() {
		t.Helper()
		if err := p.r.open(t.Context(), p.page("detail"), nil, nil); err != nil {
			t.Fatal(err)
		}
		p.show()
	}
	open()
	wantText(t, p.now, "This is available in the app.")
	if p.now.Title != "Limits" || p.now.Prompt != nil || !p.now.CanBack {
		t.Errorf("the screen is\n%s", drawn(p.now))
	}
	p.send(screen.Reply{Kind: screen.ReplyBack})
	wantText(t, p.now, "You are here")
	sent := 0
	p.s.handlers[sendAppLinkAction] = actionHandler{run: func(context.Context, *actionCall) (actionResult, error) {
		sent++
		return actionResult{}, nil
	}}
	open()
	p.choose("Send me the link by SMS")
	wantText(t, p.now, "The link was sent by SMS.|This is available in the app.")
	if sent != 1 {
		t.Errorf("sent %d times", sent)
	}
	p.wantProblems()
}

// A run inside a FormScope still sees the form after it has waited.
//
// Verifies: CHN-009, STA-020.
func TestARunKeepsItsFormScope_CHN_009(t *testing.T) {
	t.Parallel()
	pg := testPage{
		forms:      arr{obj{"name": "f", "fields": arr{formField("a")}}},
		appChannel: obj{"userData": "plux"},
		root: w("FormScope", obj{"form": "f"}, slot("child", w("FilledButton", nil, label("Go"), on("onPressed",
			obj{"action": "biometricAuth", "id": "ask", "input": obj{"reason": "Sure?"}, "onSuccess": "say"}, says(expr(`"typed " + page.f.values.a`)))))),
	}
	project := pg.project(t)
	for _, file := range []string{appFile, pluginFile} {
		editDoc(t, project, file, func(doc map[string]any) { doc["capabilities"] = map[string]any{"deviceApis": []any{"biometrics"}} })
	}
	rel, err := Open(compile(t, project), Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	p := dial(t, rel, "detail")
	p.choose("Go")
	if p.now.Title != "Sure?" {
		t.Fatalf("the screen is\n%s", drawn(p.now))
	}
	if root := p.r.stack[0].env.added("form"); root == nil || root.alias == nil || root.alias.scope != p.s.top().state || root.alias.form != "f" {
		t.Errorf("the run sees %+v as its form", root)
	}
	if err := p.s.top().state.view().write("page.f.values.a", "abc", false); err != nil {
		t.Fatal(err)
	}
	p.choose("Yes")
	wantText(t, p.now, "typed abc")
	p.wantProblems()
	// The form is gone from the release.
	wantCode(t, func() error {
		x := &run{}
		zero := 0
		return p.r.loadEnv(x, savedEnv{Page: &zero, Roots: []savedRoot{{Name: "form", Form: "gone"}}})
	}(), plxerr.TextSessionUnknown)
}
