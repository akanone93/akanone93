// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"fmt"
	"math/rand/v2"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

func wantText(t testing.TB, s screen.Screen, want string) {
	t.Helper()
	if got := texts(s); got != want {
		t.Errorf("the screen says %q, want %q", got, want)
	}
}

func wantOptions(t testing.TB, s screen.Screen, want string) {
	t.Helper()
	if got := labels(s); got != want {
		t.Errorf("the screen offers %q, want %q", got, want)
	}
}

func wantPrompt(t testing.TB, s screen.Screen, kind screen.PromptKind, label string) {
	t.Helper()
	if s.Prompt == nil || s.Prompt.Kind != kind || s.Prompt.Label != label {
		t.Fatalf("want the prompt %q of kind %d on\n%s", label, kind, drawn(s))
	}
}

func fieldBox(name, title string) obj {
	const form = "send"
	return w("TextFormField", obj{"value": expr("page." + form + ".values." + name), "decoration": obj{"labelText": title}},
		writes("onChanged", "page."+form+".values."+name),
		on("onEditingComplete", obj{"action": "setState", "id": "touch", "input": obj{"path": "page." + form + ".touched." + name, "value": true}}))
}

func formField(name string, validators ...any) obj {
	out := obj{"name": name, "type": "string", "initial": ""}
	if len(validators) > 0 {
		out["validators"] = validators
	}
	return out
}

func rule(kind string, more obj) obj {
	out := obj{"kind": kind}
	for k, v := range more {
		out[k] = v
	}
	return out
}

// sendPage is a form with a PIN between its fields.
func sendPage() testPage {
	pin := fieldBox("pin", "PIN")
	pin["props"].(obj)["obscureText"] = true
	return testPage{
		forms: arr{obj{"name": "send", "fields": arr{
			formField("to", rule("required", obj{"message": "Who gets it?"}), rule("length", obj{"min": 3})),
			obj{"name": "pin", "type": "string", "initial": "", "sensitive": true, "validators": arr{rule("regex", obj{"pattern": "^[0-9]{4}$", "message": "Four digits"})}},
			formField("note"),
		}}},
		root: column(
			txt("Before the name"), fieldBox("to", "To"),
			txt("Before the PIN"), pin,
			txt("Before the note"), fieldBox("note", "Note"),
			txt("At the end"),
			w("TextButton", nil, label("Help"), on("onPressed", says("help"))),
			w("FilledButton", nil, label("Send"), submitThen(goesNext())),
		),
	}
}

// Verifies: CHN-004.
// Verifies: USSD-015.
//
// A secret is asked for last and submits the form in the same call, for it
// is not in the snapshot (ADR-0124).
func TestFormIsFilledInOneAnswerPerScreen_USSD_015(t *testing.T) {
	t.Parallel()
	p := play(t, sendPage().release(t), sessionOptions{})
	p.again = true
	wantPrompt(t, p.now, screen.PromptInput, "To")
	wantText(t, p.now, "Before the name")
	if p.now.Prompt.Optional || p.now.CanBack || !p.now.CanHome {
		t.Errorf("the first input can be skipped or left backwards\n%s", drawn(p.now))
	}
	if s := p.reply(screen.Reply{Kind: screen.ReplySkip}); s.Error == "" {
		t.Error("a required input was skipped")
	}
	if s := p.typed("ab"); s.Error != "Enter at least 3 characters" && !strings.Contains(s.Error, "3") {
		t.Errorf("error %q for a name that is too short", s.Error)
	}
	wantPrompt(t, p.now, screen.PromptInput, "To")
	p.typed("Abebe")
	wantPrompt(t, p.now, screen.PromptInput, "Note")
	wantText(t, p.now, "Before the note")
	if !p.now.Prompt.Optional || !p.now.CanBack {
		t.Error("the note is optional and has an input before it")
	}
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantPrompt(t, p.now, screen.PromptInput, "To")
	p.typed("Almaz")
	p.reply(screen.Reply{Kind: screen.ReplySkip})
	wantPrompt(t, p.now, screen.PromptSecret, "PIN")
	wantText(t, p.now, "Before the PIN|At the end|What you type can be seen on the screen.")
	if s := p.reply(screen.Reply{Kind: screen.ReplySecret, Text: "12x"}); s.Error != "Four digits" {
		t.Errorf("error %q for a PIN with a letter", s.Error)
	}
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: "7391"})
	wantText(t, p.now, "You are here")
	if !p.now.CanBack {
		t.Error("there is a page below")
	}
	data, err := p.s.Snapshot()
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(data), "7391") {
		t.Error("the PIN is in the snapshot")
	}
	if !strings.Contains(strings.Join(p.r.fired, " "), "secret") {
		t.Error("the PIN was not sent as a secret")
	}
	// The PIN is gone, so the form needs it again before it is sent again.
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantPrompt(t, p.now, screen.PromptSecret, "PIN")
}

// Verifies: USSD-017.
//
// A submit that a rule refuses asks for the first wrong field again.
func TestRefusedSubmitAsksForTheField_USSD_017(t *testing.T) {
	t.Parallel()
	pg := testPage{
		forms: arr{obj{"name": "send", "fields": arr{
			formField("a"),
			formField("b", rule("custom", obj{"rule": expr("value != form.a"), "message": "Not the same twice"})),
		}}},
		root: column(fieldBox("a", "A"), fieldBox("b", "B"), w("FilledButton", nil, label("Send"), submitThen(goesNext()))),
	}
	p := play(t, pg.release(t), sessionOptions{})
	p.typed("one")
	p.typed("two")
	wantOptions(t, p.now, "Send")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantPrompt(t, p.now, screen.PromptInput, "A")
	p.typed("two")
	wantPrompt(t, p.now, screen.PromptInput, "B")
	if p.now.Error != "Not the same twice" {
		t.Errorf("error %q", p.now.Error)
	}
	p.typed("three")
	p.choose("Send")
	wantText(t, p.now, "You are here")
}

// Verifies: USSD-015.
//
// A form that stays on its page after the submit needs its secret again for
// the next one, and one that failed asks for it at once.
func TestSecretIsAskedForEachSubmit_USSD_015(t *testing.T) {
	t.Parallel()
	pg := sendPage()
	body := pg.root["children"].(arr)
	body[len(body)-1] = w("FilledButton", nil, label("Send"), submitThen(says("sent")))
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	pin := screen.Reply{Kind: screen.ReplySecret, Text: "7391"}
	p.typed("Abebe")
	p.typed("note")
	p.reply(pin)
	wantText(t, p.now, "sent|At the end")
	wantOptions(t, p.now, "Help|Send")
	p.choose("Help")
	p.choose("Send")
	wantPrompt(t, p.now, screen.PromptSecret, "PIN")
	p.reply(pin)
	wantText(t, p.now, "sent|At the end")

	// The run fails without a word of its own.
	p.choose("Send")
	p.r.fails = true
	if s := p.reply(pin); s.Error != "That did not work. Try again." || s.Prompt.Kind != screen.PromptSecret {
		t.Errorf("after a failed run the screen is\n%s", drawn(s))
	}
	p.r.fails = false
	p.reply(pin)
	wantText(t, p.now, "sent|At the end")
}

// Verifies: USSD-015.
//
// A form with two secrets cannot be sent, for the first is gone when the
// second comes. The session says so to those who run it.
func TestTwoSecretsAreReported_USSD_015(t *testing.T) {
	t.Parallel()
	secret := func(name string) obj { return obj{"name": name, "type": "string", "initial": "", "sensitive": true} }
	pg := testPage{
		state: arr{obj{"id": "01f0c450-6c00-7000-8000-000000000970", "name": "key", "type": "string", "default": "", "sensitive": true}},
		forms: arr{obj{"name": "send", "fields": arr{secret("a")}}},
		root: column(
			fieldBox("a", "A"), w("SecureTextField", obj{"value": expr("page.key"), "label": "Key"}, writes("onChanged", "page.key")),
			w("FilledButton", nil, label("Send"), submitThen(says("sent"))), w("TextButton", nil, label("Off"), on("onPressed", says("x")), obj{"props": obj{"enabled": false}}),
		),
	}
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	if err := p.s.reply(t.Context(), screen.Reply{Kind: screen.ReplySecret, Text: "first-secret"}); err != nil {
		t.Fatal(err)
	}
	problems := p.s.takeProblems()
	if len(problems) != 1 || !strings.Contains(problems[0].Error(), "one secret at a time") || strings.Contains(problems[0].Error(), "first-secret") {
		t.Errorf("problems %v", problems)
	}
	p.show()
	wantPrompt(t, p.now, screen.PromptSecret, "Key")
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: "second-secret"})
	// Nothing says whether a value outside of a form was accepted, so the
	// page asks for it until it is left.
	wantPrompt(t, p.now, screen.PromptSecret, "Key")
	wantText(t, p.now, "sent|What you type can be seen on the screen.")
	data, err := p.s.Snapshot()
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(data), "-secret") {
		t.Error("a secret is in the snapshot")
	}
}

func rows() (types, state arr) {
	return arr{obj{"name": "Person", "fields": arr{obj{"name": "id", "type": "string"}, obj{"name": "name", "type": "string"}, obj{"name": "note", "type": "string"}}}},
		arr{
			entryOf("people", "list<Person>", arr{obj{"id": "a", "name": "Abebe", "note": ""}, obj{"id": "b", "name": "Almaz", "note": ""}}),
			entryOf("words", "list<string>", arr{"x", "y"}),
			entryOf("said", "string", ""),
		}
}

// Verifies: CHN-003.
//
// Lists give each row its item and index, also one inside another, and each
// row's input is one of its own.
func TestRowsHaveTheirOwnInputs_CHN_003(t *testing.T) {
	t.Parallel()
	types, state := rows()
	pg := testPage{types: types, state: state, root: column(
		w("ForEach", obj{"items": expr("page.people")}, slot("item", column(
			txt(expr("item.name")),
			w("TextField", obj{"decoration": obj{"labelText": "Note"}}, on("onChanged", set("page.said", expr(`page.said + item.id + string(index) + event`)))),
			w("ListView", obj{"items": expr("page.words")}, slot("item", w("TextButton", nil, label2(expr(`item + string(index)`)), on("onPressed", says(expr("item")))))),
		))),
		w("ListView", obj{"items": expr("page.none")}, slot("item", txt("row")), slot("empty", txt("No rows"))),
		w("GridView", obj{"items": expr("page.words"), "status": "loading", "crossAxisCount": 2}, slot("item", txt("row")), slot("loading", txt("Wait"))),
		txt(expr("page.said")),
	)}
	pg.state = append(pg.state, entryOf("none", "list<string>", arr{}))
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	wantText(t, p.now, "Abebe")
	p.typed("!")
	wantText(t, p.now, "Almaz")
	p.typed("?")
	wantText(t, p.now, "No rows|Wait|a0!b1?")
	wantOptions(t, p.now, "x0|y1|x0|y1")
	p.choose("y1")
	wantText(t, p.now, "y|No rows|Wait|a0!b1?")
}

func label2(v any) obj { return slot("child", txt(v)) }

// Verifies: USSD-017.
//
// A reply counts for what was on the screen: when the list changed since, it
// is refused and the new list is shown.
func TestChangedListRefusesTheChoice_USSD_017(t *testing.T) {
	t.Parallel()
	types, state := rows()
	pg := testPage{types: types, state: state, root: column(
		w("ForEach", obj{"items": expr("page.people")}, slot("item", w("TextButton", nil, label2(expr("item.name")), on("onPressed", says(expr("item.id")))))),
		w("ForEach", obj{"items": expr("page.words")}, slot("item", w("TextButton", nil, label2(expr("item")), on("onPressed", says(expr("item")))))),
	)}
	p := play(t, pg.release(t), sessionOptions{})
	view := p.s.top().state.view()
	change := func(name string, v pxl.Value) {
		t.Helper()
		if err := view.write("page."+name, v, false); err != nil {
			t.Fatal(err)
		}
	}
	person := func(id, name string) pxl.Map { return pxl.Map{"id": id, "name": name, "note": ""} }

	// A label alone may change: the option is still the same.
	change("people", pxl.List{person("a", "Abebe B."), person("b", "Almaz")})
	if s := p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: 0}); s.Error != "" || !strings.HasPrefix(texts(s), "a") {
		t.Errorf("a new label refused the choice\n%s", drawn(s))
	}
	for name, v := range map[string]pxl.Value{
		"people": pxl.List{person("b", "Almaz"), person("a", "Abebe")},
		"words":  pxl.List{"x", "z"}, // Rows without a key are told apart by what they are.
	} {
		fired := len(p.r.fired)
		change(name, v)
		s := p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: 0})
		if s.Error != "This screen has changed. Please choose again." || len(p.r.fired) != fired {
			t.Errorf("%s: the changed list took the choice\n%s", name, drawn(s))
		}
	}
	if s := p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: 0}); s.Error != "" || !strings.HasPrefix(texts(s), "b") {
		t.Errorf("the choice from the new list was not taken\n%s", drawn(s))
	}
	for _, r := range []screen.Reply{{Kind: screen.ReplyChoice, Index: 9}, {Kind: screen.ReplyText, Text: "x"}, {Kind: screen.ReplyContinue}} {
		if s := p.reply(r); s.Error != "Choose one of the options." {
			t.Errorf("reply %v gives the error %q", r.Kind, s.Error)
		}
	}
}

// Verifies: CHN-006.
//
// The channel's settings of a node hide it, name it and replace it.
func TestChannelSettingsOfNodes_CHN_006(t *testing.T) {
	t.Parallel()
	pg := testPage{channels: obj{"ussd": obj{"title": "Short title"}}, state: arr{entryOf("off", "bool", false)}, root: column(
		column(txt("Hidden"), w("TextButton", nil, label("Hidden too"), on("onPressed", says("x"))))["children"].(arr)[0],
		w("Column", nil, kids(txt("Gone"), w("TextButton", nil, label("Gone too"), on("onPressed", says("x")))), ussd(obj{"hide": true})),
		w("Column", nil, kids(txt("Not visible")), obj{"visible": expr("page.off")}),
		w("Card", nil, slot("child", txt("Long text of a card")), ussd(obj{"text": "Card in short"})),
		w("Image", obj{"source": obj{"url": "https://a.example/map.png"}}, ussd(obj{"alternative": w("TextButton", nil, label("Read the way"), on("onPressed", says("way")))})),
		w("FilledButton", nil, label("A very long label"), on("onPressed", says("short")), ussd(obj{"label": "Go"})),
		w("TextField", obj{"decoration": obj{"labelText": "A long label of a field"}}, ussd(obj{"label": "Name"})),
	)}
	p := play(t, pg.release(t), sessionOptions{})
	if p.now.Title != "Short title" {
		t.Errorf("title %q", p.now.Title)
	}
	wantText(t, p.now, "Hidden|Card in short")
	wantPrompt(t, p.now, screen.PromptInput, "Name")
	p.typed("x")
	wantOptions(t, p.now, "Read the way|Go")
	if p.choose("Read the way"); texts(p.now) != "way" {
		t.Errorf("the alternative says %q", texts(p.now))
	}
}

// Verifies: CHN-008.
//
// A page with nothing for the channel says where to find it, never nothing.
func TestPageIsNeverEmpty_CHN_008(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		page testPage
		want string
	}{
		"hidden":  {testPage{state: arr{entryOf("off", "bool", false)}, root: column(w("Column", nil, kids(txt("Hidden")), obj{"visible": expr("page.off")}))}, "This is available in the app."},
		"blocked": {testPage{raw: true, root: column(w("Sparkline", obj{"values": arr{1.0, 2.0}}), w("SignaturePad", nil))}, "This is available in the app."},
		"silent":  {testPage{raw: true, root: w("SizedBox", nil)}, "This is available in the app."},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p := play(t, c.page.release(t), sessionOptions{})
			wantText(t, p.now, c.want)
			if p.now.Prompt != nil || !p.now.CanHome {
				t.Errorf("a page without content asks something\n%s", drawn(p.now))
			}
			if s := p.reply(screen.Reply{Kind: screen.ReplyContinue}); s.Error != "" {
				t.Errorf("error %q", s.Error)
			}
			var refused int
			for _, err := range p.s.takeProblems() {
				if strings.Contains(err.Error(), "does not run on the channel") {
					refused++
				}
			}
			if want := map[string]int{"blocked": 2}[name]; refused != want {
				t.Errorf("%d elements were reported, want %d", refused, want)
			}
		})
	}
	p := play(t, testPage{root: w("TextField", obj{"decoration": obj{"labelText": "Only"}})}.release(t), sessionOptions{})
	wantText(t, p.typed("x"), "Done.")
}

// Verifies: CHN-003.
//
// The view speaks the session's language, and English where it has none.
func TestViewSpeaksAmharic_CHN_003(t *testing.T) {
	t.Parallel()
	pg := testPage{state: arr{entryOf("born", "date?", nil)}, root: column(
		w("Switch", obj{"value": false}, obj{"semantics": obj{"label": "News"}}, on("onChanged", says("ok"))),
		w("AmountInput", obj{"label": "Amount", "currency": "ETB"}),
		w("DualCalendarDatePicker", obj{"value": expr("page.born"), "calendar": "ethiopic"}, obj{"semantics": obj{"label": "Born"}}, writes("onChanged", "page.born")),
		txt(expr(`string(page.born ?? date("2000-01-01"))`)),
	)}
	rel := pg.release(t)
	p := play(t, rel, sessionOptions{locale: "am"})
	wantOptions(t, p.now, "አዎ|አይ")
	p.choose("አዎ")
	if s := p.typed("x"); s.Error != "እንደ 1000.50 ያለ መጠን ያስገቡ።" {
		t.Errorf("error %q", s.Error)
	}
	p.typed("20")
	// 1 Meskerem 2017 is 11 September 2024.
	wantText(t, p.typed("01/01/2017"), "2024-09-11")
	for _, key := range []viewText{textInApp, textNoMatch, textStepFailed} {
		if p.s.text(key) == play(t, rel, sessionOptions{locale: "en"}).s.text(key) {
			t.Errorf("text %d is not translated", key)
		}
	}
}

// Verifies: CHN-003.
//
// A component has its own scope and gives its slots and events to the page
// that uses it.
func TestComponentsAndVariants_CHN_003(t *testing.T) {
	t.Parallel()
	const cardID = "01f0c450-6c00-7000-8000-000000000950"
	card := obj{
		"id": cardID, "key": "card", "kind": "component", "name": "Card", "schemaVersion": "1.0.0", "version": 1, "exported": true,
		"props":  arr{obj{"name": "title", "type": "string", "required": true}, obj{"name": "tail", "type": "string", "default": "!"}},
		"events": arr{obj{"name": "onPicked", "payload": "string"}},
		"slots":  arr{obj{"name": "extra"}, obj{"name": "unused"}},
		"state":  arr{entryOf("n", "int", 0)},
		"root": column(
			txt(expr(`props.title + props.tail + string(component.n)`)),
			w("TextButton", nil, label2(expr(`"Count " + props.title`)), on("onPressed", set("component.n", expr("component.n + 1")))),
			w("Slot", obj{"name": "extra"}),
			w("Slot", obj{"name": "unused"}, slot("fallback", txt("Fallback"))),
		),
	}
	use := func(title string) obj {
		return obj{
			"component": obj{"id": cardID, "version": 1}, "props": obj{"title": title},
			"events": obj{"onPicked": obj{"steps": arr{says(expr(`page.word + event`))}}},
			"slots":  obj{"extra": txt(expr("page.word"))},
		}
	}
	pg := testPage{components: []obj{card}, state: arr{entryOf("word", "string", "outer")}, root: column(use("A"), use("B"))}
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	wantText(t, p.now, "A!0|outer|Fallback|B!0|outer|Fallback")
	p.choose("Count B")
	wantText(t, p.now, "A!0|outer|Fallback|B!1|outer|Fallback")
	p.again = false
	p.show()
	var found int
	for _, in := range p.s.top().components {
		h, env := p.s.emitted(in.state, "onPicked")
		if len(h) != 1 {
			t.Fatalf("%d handlers for the event", len(h))
		}
		p.r.fire(context.Background(), h[0], env, "!", false)
		found++
		if h, _ := p.s.emitted(in.state, "other"); h != nil {
			t.Error("a handler for an event the component does not have")
		}
	}
	if found != 2 || p.s.notices[0].Text != "outer!" {
		t.Errorf("%d instances, notices %v", found, p.s.notices)
	}
	if h, _ := p.s.emitted(p.s.app, "onPicked"); h != nil {
		t.Error("the app's scope is no component")
	}
}

// Verifies: CHN-003.
func TestContainersShowWhatADeviceShows_CHN_003(t *testing.T) {
	t.Parallel()
	state := arr{entryOf("on", "bool", true), entryOf("kind", "string", "b"), entryOf("none", "list<string>", arr{})}
	scope := func(props obj) obj {
		return w("DataScope", props, slot("loading", txt("loading")), slot("error", txt("error")), slot("empty", txt("empty")), slot("success", txt("success")))
	}
	for name, c := range map[string]struct {
		root obj
		want string
	}{
		"if":           {w("If", obj{"condition": expr("page.on")}, slot("then", txt("then")), slot("else", txt("else"))), "then"},
		"else":         {w("If", obj{"condition": expr("!page.on")}, slot("then", txt("then")), slot("else", txt("else"))), "else"},
		"match":        {w("Match", obj{"value": expr("page.kind"), "cases": arr{"a", "b"}}, slot("branches", arr{txt("A"), txt("B")}), slot("otherwise", txt("none"))), "B"},
		"otherwise":    {w("Match", obj{"value": "z", "cases": arr{"a", "b"}}, slot("branches", arr{txt("A"), txt("B")}), slot("otherwise", txt("none"))), "none"},
		"responsive":   {w("Responsive", nil, slot("compact", txt("small")), slot("expanded", txt("large"))), "small"},
		"stack":        {w("IndexedStack", obj{"index": 1}, kids(txt("0"), txt("1"))), "1"},
		"cross fade":   {w("AnimatedCrossFade", obj{"crossFadeState": "showSecond", "duration": 100}, slot("firstChild", txt("first")), slot("secondChild", txt("second"))), "second"},
		"cross fade 1": {w("AnimatedCrossFade", obj{"crossFadeState": "showFirst", "duration": 100}, slot("firstChild", txt("first")), slot("secondChild", txt("second"))), "first"},
		"data ready":   {scope(obj{"status": "ready"}), "success"},
		"data loading": {scope(obj{"status": "loading"}), "loading"},
		"data error":   {scope(obj{"status": "error"}), "error"},
		"data empty":   {scope(obj{"status": "ready", "isEmpty": true}), "empty"},
		"rows failed":  {w("ListView", obj{"items": expr("page.none"), "status": "error"}, slot("item", txt("row")), slot("error", txt("broken"))), "broken"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			wantText(t, play(t, testPage{state: state, root: c.root}.release(t), sessionOptions{}).now, c.want)
		})
	}
}

// Verifies: USSD-015.
//
// Going on from a snapshot between any two replies changes nothing.
func TestRestoredSessionsShowTheSame_USSD_015(t *testing.T) {
	t.Parallel()
	pages := mappingCases()
	releases := map[string]*Release{"form": sendPage().release(t)}
	for _, name := range []string{"input", "choice", "menu", "pin-step", "screen-stepper", "screen-tabs"} {
		releases[name] = pages[name].page.release(t)
	}
	kinds := []screen.ReplyKind{screen.ReplyChoice, screen.ReplyText, screen.ReplySecret, screen.ReplyBack, screen.ReplyHome, screen.ReplySkip, screen.ReplyContinue}
	words := []string{"", "abc", "1234", "20", "3", "0.5", "01/02/2003", "0911223344", "GB82WEST12345698765432", "123456"}
	for name, rel := range releases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			for seed := range uint64(12) {
				rnd := rand.New(rand.NewPCG(seed, 1)) //nolint:gosec // The replies only have to be the same every time.
				live, stored := play(t, rel, sessionOptions{}), play(t, rel, sessionOptions{})
				stored.again = true
				stored.restore()
				for i := range 25 {
					r := screen.Reply{Kind: kinds[rnd.IntN(len(kinds))], Index: rnd.IntN(5), Text: words[rnd.IntN(len(words))]}
					if q := live.now.Prompt; q != nil && rnd.IntN(3) > 0 {
						r.Kind = map[screen.PromptKind]screen.ReplyKind{screen.PromptChoice: screen.ReplyChoice, screen.PromptInput: screen.ReplyText, screen.PromptSecret: screen.ReplySecret}[q.Kind]
						if n := len(q.Choices); n > 0 {
							r.Index = rnd.IntN(n)
						}
					}
					a, b := drawn(live.reply(r)), drawn(stored.reply(r))
					if a != b {
						t.Fatalf("seed %d, reply %d (%d): the live session shows\n%s\nthe restored one\n%s", seed, i, r.Kind, a, b)
					}
				}
				if a, b := fmt.Sprint(live.r.fired), fmt.Sprint(stored.r.fired); a != b {
					t.Errorf("seed %d: the live session fired %s, the restored one %s", seed, a, b)
				}
			}
		})
	}
}
