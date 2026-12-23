// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Verifies: USSD-015.
//
// A wizard asks the inputs of a step, checks them before the next one, and
// goes a step back where a device does.
func TestWizardGoesStepByStep_USSD_015(t *testing.T) {
	t.Parallel()
	pg := testPage{
		forms: arr{obj{"name": "send", "fields": arr{
			formField("a", rule("required", obj{"message": "Enter A"})), formField("b"),
			obj{"name": "same", "type": "string", "initial": "", "validators": arr{rule("custom", obj{"rule": expr(`form.a == "" || value == form.a`), "message": "Not the same"})}},
		}}},
		root: w("FormScope", obj{"form": "send"}, slot("child", w("WizardForm", obj{"titles": arr{"You", "Them"}, "stepFields": arr{"a, same", "b"}}, kids(
			column(txt("About you"), fieldBox("same", "Same"), fieldBox("a", "A")), column(txt("About them"), fieldBox("b", "B")),
		), on("onSubmit", goesNext()), on("onNext", says(expr(`"to " + string(event)`)))))),
	}
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	wantText(t, p.now, "1/2 You|About you")
	p.typed("x")
	p.typed("x")
	wantOptions(t, p.now, "Next")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantPrompt(t, p.now, screen.PromptInput, "A")
	p.typed("y")
	// The first field is wrong now that the second is another.
	wantPrompt(t, p.now, screen.PromptInput, "Same")
	if p.now.Error != "Not the same" {
		t.Errorf("error %q", p.now.Error)
	}
	p.typed("y")
	p.choose("Next")
	wantText(t, p.now, "to 1|2/2 Them|About them")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantOptions(t, p.now, "Next")
	p.choose("Next")
	p.reply(screen.Reply{Kind: screen.ReplySkip})
	wantOptions(t, p.now, "Submit|Back")
	p.choose("Submit")
	wantText(t, p.now, "You are here")
}

// A wizard does not go on with a field that was never filled in.
func TestWizardAsksForMissingFields_USSD_017(t *testing.T) {
	t.Parallel()
	pg := testPage{
		forms: arr{obj{"name": "send", "fields": arr{formField("a", rule("required", obj{"message": "Enter A"}))}}},
		root: w("FormScope", obj{"form": "send"}, slot("child", w("WizardForm", obj{"titles": arr{"One"}, "stepFields": arr{"a"}}, kids(
			txt("No field is shown here"),
		), on("onSubmit", goesNext())))),
	}
	p := play(t, pg.release(t), sessionOptions{})
	p.choose("Submit")
	if len(p.r.fired) != 0 || texts(p.now) == "You are here" {
		t.Error("the form went out without its field")
	}
}

// Verifies: USSD-015.
//
// A question of a run takes the whole screen, and its answer goes back to
// the run.
func TestQuestionsOfARun_USSD_015(t *testing.T) {
	t.Parallel()
	rel := testPage{root: column(txt("Page"), w("TextButton", nil, label("Go"), on("onPressed", says("gone"))))}.release(t)
	for name, c := range map[string]struct {
		question question
		reply    screen.Reply
		screen   string
		answer   string
		refused  screen.Reply
	}{
		"pin": {
			question{Kind: questionPIN, Title: "Your PIN", Lines: []string{"To go on"}, Notice: "It can be seen", Error: "Wrong"},
			screen.Reply{Kind: screen.ReplySecret, Text: "1234"},
			`{"back":true,"body":["To go on","! It can be seen"],"error":"Wrong","prompt":"secret|pin|PIN|","title":"Your PIN"}`,
			"cancelled=false choice=0 secret=4",
			screen.Reply{Kind: screen.ReplySecret, Text: " "},
		},
		"approval": {
			question{Kind: questionApproval, Lines: []string{"ETB 5 to Almaz"}, Label: "PIN to confirm"},
			screen.Reply{Kind: screen.ReplyBack},
			`{"back":true,"body":["ETB 5 to Almaz"],"prompt":"secret|pin|PIN to confirm|"}`,
			"cancelled=true choice=0 secret=0",
			screen.Reply{Kind: screen.ReplyChoice, Index: 1},
		},
		"choice": {
			question{Kind: questionChoice, Title: "Sure?", Choices: []string{"Yes", "No"}},
			screen.Reply{Kind: screen.ReplyChoice, Index: 1},
			`{"back":true,"choices":["Yes","No"],"prompt":"choice|||","title":"Sure?"}`,
			"cancelled=false choice=1 secret=0",
			screen.Reply{Kind: screen.ReplyChoice, Index: 2},
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p := play(t, rel, sessionOptions{})
			p.r.waiting = &c.question
			// The question came after the screen, so the choice is not for it.
			if s := p.reply(screen.Reply{Kind: screen.ReplyChoice}); s.Error == "" || len(p.r.answers)+len(p.r.fired) != 0 {
				t.Errorf("a reply to another screen was taken as an answer\n%s", drawn(s))
			}
			if s := p.reply(c.refused); s.Error == "" || len(p.r.answers) != 0 {
				t.Errorf("reply %v was taken as an answer", c.refused.Kind)
			}
			p.s.view.Error = ""
			p.show()
			var got, want any
			if err := json.Unmarshal([]byte(drawn(p.now)), &got); err != nil {
				t.Fatal(err)
			}
			if err := json.Unmarshal([]byte(c.screen), &want); err != nil {
				t.Fatal(err)
			}
			if !sameValue(pxlOf(got), pxlOf(want)) {
				t.Errorf("the question is shown as\n%s", drawn(p.now))
			}
			p.reply(c.reply)
			if strings.Join(p.r.answers, ",") != c.answer {
				t.Errorf("answers %v, want %s", p.r.answers, c.answer)
			}
			wantText(t, p.now, "Page")
		})
	}
}

// pxlOf makes lists and objects of JSON those of PXL.
func pxlOf(v any) pxl.Value {
	switch x := v.(type) {
	case []any:
		out := pxl.List{}
		for _, item := range x {
			out = append(out, pxlOf(item))
		}
		return out
	case map[string]any:
		out := pxl.Map{}
		for k, item := range x {
			out[k] = pxlOf(item)
		}
		return out
	default:
		return x
	}
}

// Verifies: CHN-003.
//
// Each shape of menu sends what the device's menu sends.
func TestMenusSendTheirEntry_CHN_003(t *testing.T) {
	t.Parallel()
	entries := func(names ...string) arr {
		var out arr
		for _, n := range names {
			out = append(out, obj{"label": n, "icon": obj{"name": "home"}})
		}
		return out
	}
	for typ, c := range map[string]struct {
		props obj
		more  obj
		event string
		want  string
	}{
		"BottomNavigationBar":  {obj{"items": entries("A", "B")}, nil, "onTap", "1"},
		"NavigationDrawer":     {obj{"destinations": entries("A", "B")}, slot("header", txt("Top")), "onDestinationSelected", "1"},
		"NavigationRail":       {obj{"destinations": entries("A", "B")}, nil, "onDestinationSelected", "1"},
		"TabBar":               {obj{"tabs": entries("A", "B")}, nil, "onTap", "1"},
		"CupertinoContextMenu": {obj{"actions": arr{obj{"label": "A"}, obj{"label": "B"}}}, slot("child", txt("Child")), "onAction", "1"},
		"MenuAnchor":           {obj{"items": arr{obj{"value": "a", "label": "A"}, obj{"value": "b", "label": "B"}}}, slot("child", txt("Child")), "onSelected", `"b"`},
	} {
		t.Run(typ, func(t *testing.T) {
			t.Parallel()
			p := play(t, testPage{root: w(typ, c.props, c.more, on(c.event, says("taken")))}.release(t), sessionOptions{})
			wantOptions(t, p.now, "A|B")
			p.choose("B")
			if got := strings.Join(p.r.fired, " "); got != c.want {
				t.Errorf("the menu sends %s, want %s", got, c.want)
			}
		})
	}
}

// Verifies: CHN-003.
//
// A variant shows the arm of the assignment, and the first without one.
func TestVariantShowsItsArm_CHN_003(t *testing.T) {
	t.Parallel()
	rel := testPage{
		experiment: obj{
			"id": "01f0c450-6c00-7000-8000-000000000706", "key": "layout", "kind": "experiment", "schemaVersion": "1.0.0", "scope": "subtree", "salt": "layout-1",
			"primaryMetric": obj{"direction": "increase", "event": "purchase", "kind": "proportion"},
			"variants":      arr{obj{"name": "control", "control": true, "weight": 50}, obj{"name": "wide", "weight": 50}},
		},
		root: column(txt("Page"), obj{"type": "Variant", "experiment": "layout", "control": txt("Control"), "variants": obj{"wide": txt("Wide")}}),
	}.release(t)
	p := play(t, rel, sessionOptions{})
	p.s.experiments = pxl.Map{}
	p.show()
	wantText(t, p.now, "Page|Control")
	p.s.experiments = pxl.Map{"layout": "wide"}
	p.show()
	wantText(t, p.now, "Page|Wide")
}

// Verifies: CHN-003.
func TestDataScopeFollowsItsSource_CHN_003(t *testing.T) {
	t.Parallel()
	rel := testPage{
		dataSources: arr{obj{"id": "01f0c450-6c00-7000-8000-000000000960", "name": "news", "kind": "static", "type": "list<string>", "config": obj{"value": arr{"x"}}, "mock": arr{"x"}}},
		root: column(w("DataScope", obj{"source": "news"},
			slot("loading", txt("loading")), slot("error", txt("error")), slot("empty", txt("empty")), slot("success", txt("success")))),
	}.release(t)
	p := play(t, rel, sessionOptions{})
	for want, source := range map[string]pxl.Map{
		"loading": {"status": "loading", "value": nil}, "error": {"status": "error", "value": nil},
		"empty": {"status": "ready", "value": pxl.List{}}, "success": {"status": "ready", "value": pxl.List{"x"}},
	} {
		p.s.top().state.setData("news", source)
		p.show()
		wantText(t, p.now, want)
	}
}

// Verifies: CHN-003.
func TestMoreOfTheMappings_CHN_003(t *testing.T) {
	t.Parallel()
	never := says("taken")
	for name, c := range map[string]struct {
		page    testPage
		text    string
		options string
		pick    string
		fired   string
	}{
		"endless list":  {testPage{state: arr{entryOf("words", "list<string>", arr{"a"})}, root: w("InfiniteList", obj{"items": expr("page.words"), "hasMore": true, "status": "loading"}, slot("item", txt(expr("item"))), slot("loading", txt("Wait")), on("onEndReached", never))}, "a|Wait", "Show more", "Show more", "null"},
		"retry":         {testPage{root: w("ErrorState", obj{"title": "Broken", "message": "Sorry", "retryLabel": "Again"}, on("onRetry", never))}, "Broken|Sorry", "Again", "Again", "null"},
		"suggestions":   {testPage{root: column(w("SearchField", obj{"suggestions": arr{"Bole"}, "hint": "Where"}, on("onSuggestionSelected", never)), w("If", obj{"condition": false}, slot("then", txt("x")))), raw: true}, "", "", "", ""},
		"consent link":  {testPage{root: column(w("ConsentCheckbox", obj{"value": false, "label": "I accept", "documentVersion": "v1", "linkLabel": "Read"}, on("onChanged", never), on("onLinkTap", never)))}, "", "Yes|No", "Yes", "true"},
		"offer":         {testPage{root: w("PromoBanner", obj{"title": "Offer"})}, "Offer", "", "", ""},
		"checkout slot": {testPage{root: w("CartSummary", obj{"lines": arr{}, "subtotal": money("1"), "total": money("1")}, slot("checkout", w("FilledButton", nil, label("Pay"), on("onPressed", never))))}, "Subtotal: ETB 1.00|Total: ETB 1.00", "Pay", "Pay", "null"},
		"banner":        {testPage{root: w("MaterialBanner", nil, slot("content", txt("Look")), slot("actions", arr{w("TextButton", nil, label("Close"), on("onPressed", never))}))}, "Look", "Close", "Close", "null"},
		"close":         {testPage{root: column(w("CloseButton", nil, on("onPressed", never)), w("BackButton", nil))}, "", "Close", "Close", "null"},
		"locked": {testPage{root: column(txt("x"), w("RadioListTile", obj{"value": "a", "groupValue": "a"}, slot("title", txt("A"))), w("RadioListTile", obj{"value": "b", "groupValue": "a"}, slot("title", txt("B"))),
			w("DropdownMenu", obj{"dropdownMenuEntries": arr{obj{"value": "a", "label": "Basic"}}, "initialSelection": "a"}, slot("label", txt("Plan"))),
			w("AmountInput", obj{"label": "Sum", "currency": "ETB", "value": money("5")}, obj{"visible": false}),
			w("TextButton", nil, label("Off"), on("onPressed", never), obj{"visible": false}))}, "x|A|Plan: Basic", "", "", ""},
		"markdown": {testPage{root: w("MarkdownView", obj{"source": "Not [a link, 5 \\* 5 [x] `code`!\n![A picture](a.png)\n\n+ [a@b.example](a@b.example)"})}, "Not [a link, 5 * 5 [x] code! A picture|a@b.example", "", "", ""},
		"seconds":  {testPage{root: column(w("CountdownTimer", obj{"endsAt": "2026-03-16T09:30:01+03:00", "format": "dhms"}), w("CountdownTimer", obj{"endsAt": "2026-03-16T09:30:01+03:00", "format": "hms"}), w("CountdownTimer", obj{"endsAt": "2020-01-01T00:00:00Z"}))}, "2d 00:00:01|48:00:01|00:00:00", "", "", ""},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p := play(t, c.page.release(t), sessionOptions{})
			wantText(t, p.now, c.text)
			wantOptions(t, p.now, c.options)
			if c.pick != "" {
				p.choose(c.pick)
			}
			if got := strings.Join(p.r.fired, " "); got != c.fired {
				t.Errorf("the page fired %q, want %q", got, c.fired)
			}
		})
	}
}

// Verifies: USSD-015.
//
// The app names the channel's own controls.
func TestAppNamesTheControls_USSD_015(t *testing.T) {
	t.Parallel()
	p := play(t, testPage{root: txt("Page"), appChannel: obj{"controls": obj{"more": "Next page", "back": "Return"}}}.release(t), sessionOptions{})
	if got := p.now.Labels; got["more"] != "Next page" || got["back"] != "Return" || len(got) != 2 {
		t.Errorf("labels %v", got)
	}
}

// Verifies: CHN-004.
//
// A place on the page that cannot be read ends the session, it does not
// start again somewhere else.
func TestUnreadablePlaceIsRefused_CHN_004(t *testing.T) {
	t.Parallel()
	rel := testPage{root: txt("Page")}.release(t)
	for name, raw := range map[string]string{"type": `[]`, "unknown": `{"other":1}`, "null page": `{"pages":[null]}`, "more": `{} {}`} {
		p := play(t, rel, sessionOptions{})
		p.s.view, p.s.parts[viewPart] = nil, json.RawMessage(raw)
		if _, err := p.s.screen(); err == nil {
			t.Errorf("%s: the screen is shown", name)
		}
		if err := p.s.reply(t.Context(), screen.Reply{Kind: screen.ReplyBack}); err == nil {
			t.Errorf("%s: the reply is taken", name)
		}
	}
}

// Verifies: CHN-003.
//
// Two dinar amounts show why three digits after a separator are not always
// a mistake.
func TestAmountWithThreeDecimals_CHN_003(t *testing.T) {
	t.Parallel()
	rel := testPage{root: w("AmountInput", obj{"label": "x", "currency": "KWD"}, on("onChanged", says("taken")))}.release(t)
	for typed, want := range map[string]string{"1.250": `{"amount":"1.250","currency":"KWD"}`, "1,250": "", "1,25": `{"amount":"1.25","currency":"KWD"}`} {
		p := play(t, rel, sessionOptions{})
		p.typed(typed)
		if got := strings.Join(p.r.fired, " "); got != want {
			t.Errorf("%q sends %q, want %q", typed, got, want)
		}
	}
}
