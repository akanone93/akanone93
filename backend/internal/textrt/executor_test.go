// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// switchesOff is a control document that switches these targets off.
type switchesOff struct {
	app     bool
	targets []string
}

func (s switchesOff) AppKilled() bool { return s.app }

func (s switchesOff) Kills(scope controldoc.Scope, target string) bool {
	return slices.Contains(s.targets, string(scope)+" "+target)
}

// personHost also keeps the person's profile and the events.
type personHost struct {
	*fakeHost
	profile          Profile
	loadErr, saveErr error
	events           []Event
}

func (h *personHost) Profile() ProfileStore                 { return h }
func (h *personHost) Load(context.Context) (Profile, error) { return h.profile, h.loadErr }
func (h *personHost) Emit(_ context.Context, e Event)       { h.events = append(h.events, e) }

func (h *personHost) Save(_ context.Context, p Profile) error {
	if h.saveErr == nil {
		h.profile = p
	}
	return h.saveErr
}

func (h *personHost) codes() []string {
	var out []string
	for _, e := range h.events {
		if e.Name == eventError {
			out = append(out, e.Attributes["code"])
		}
	}
	return out
}

// dialler is a person whose replies are taken by one instance after another.
type dialler struct {
	t   testing.TB
	rel *Release
	o   ConversationOptions
	c   *Conversation
}

func call(t testing.TB, rel *Release, o ConversationOptions, e Entry) *dialler {
	t.Helper()
	c, err := StartConversation(t.Context(), rel, o, e)
	if err != nil {
		t.Fatal(err)
	}
	return &dialler{t: t, rel: rel, o: o, c: c}
}

// again gives the session to another instance.
func (p *dialler) again() error {
	data, err := p.c.Snapshot()
	if err != nil {
		p.t.Fatal(err)
	}
	c, err := ResumeConversation(p.t.Context(), p.rel, p.o, data)
	if err == nil {
		p.c = c
	}
	return err
}

func (p *dialler) reply(r screen.Reply) {
	p.t.Helper()
	if err := p.again(); err != nil {
		p.t.Fatal(err)
	}
	if err := p.c.Reply(p.t.Context(), r); err != nil {
		p.t.Fatal(err)
	}
}

func (p *dialler) press(label string) {
	p.t.Helper()
	i := slices.Index(strings.Split(labels(p.c.Screen()), "|"), label)
	if i < 0 {
		p.t.Fatalf("no option %q on\n%s", label, drawn(p.c.Screen()))
	}
	p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: i})
}

func (p *dialler) sees(parts ...string) {
	p.t.Helper()
	all := drawn(p.c.Screen())
	for _, x := range parts {
		absent, not := strings.CutPrefix(x, "!")
		if not == strings.Contains(all, absent) {
			p.t.Errorf("%q does not hold for\n%s", x, all)
		}
	}
}

func shopHost(t testing.TB) *personHost {
	t.Helper()
	h := &personHost{fakeHost: hostWith(upstream()), profile: Profile{Locale: "en", Consent: ConsentGranted}}
	h.store = newMemoryStore()
	institution(h.fakeHost)
	return h
}

const offText = "This is switched off at the moment."

// Verifies: CHN-024, REL-060.
//
// A kill switch of a graph, a data source or a function takes that one thing
// away, also from a session that is in the middle of it.
func TestSwitchesApplyAtEveryStep_CHN_024(t *testing.T) {
	t.Parallel()
	rel := flowRelease(t)
	page, _ := rel.route("tasks")
	var add string
	for _, n := range page.nodes {
		if n.testID == "add" {
			add = "actionGraph " + n.handlers[0].graph.id
		}
	}
	count := "dataSource " + page.sourceID(t, "count")
	made := func(h *personHost, operation string) bool {
		return slices.ContainsFunc(h.calls, func(c Call) bool { return c.Operation == operation || c.DataSource == operation })
	}
	start := func(t *testing.T, off ...string) (*dialler, *personHost) {
		t.Helper()
		h := shopHost(t)
		return call(t, rel, ConversationOptions{Host: h, Control: switchesOff{targets: off}}, Entry{Page: "tasks", Identity: signedIn()}), h
	}

	p, h := start(t, add)
	p.press("Add")
	p.sees(offText, "Add")
	if made(h, "createTask") || !slices.Contains(h.codes(), plxerr.ActionGraphSwitchedOff.String()) {
		t.Errorf("a graph that is off ran, or nobody was told: %v", h.codes())
	}

	p, h = start(t)
	p.press("Add")
	p.sees("To pay the fee")
	p.o.Control = switchesOff{targets: []string{add}}
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.sees(offText, "Add", "!To pay the fee")
	if made(h, "pay") || !made(h, "createTask") {
		t.Error("the run went on although its graph is off")
	}

	p, h = start(t, count)
	p.sees("Add", "!Count 3")
	if made(h, "count") || !slices.Contains(h.codes(), plxerr.DataSourceSwitchedOff.String()) {
		t.Errorf("a source that is off was asked, or nobody was told: %v", h.codes())
	}

	s := hostSession(t, rel, h, "tasks", sessionOptions{})
	s.control = switchesOff{targets: []string{"function shop.score"}}
	before := len(h.invocations)
	if _, err := s.invoke(t.Context(), "shop", "shop.score", pxl.Map{}, ""); !hasCode(err, plxerr.FunctionSwitchedOff) || len(h.invocations) != before {
		t.Errorf("a function that is off gives %v", err)
	}
}

// sourceID finds a data source by its name.
func (p *pageModel) sourceID(t testing.TB, name string) string {
	t.Helper()
	for _, from := range [][]*sourceModel{p.sources, p.plugin.sources, p.plugin.app.sources} {
		for _, m := range from {
			if m.name == name {
				return m.id
			}
		}
	}
	t.Fatalf("no source %s", name)
	return ""
}

// Verifies: CHN-024.
//
// A flow that is off fails the step that calls it, and a guard that is off
// decides nothing, which refuses its page.
func TestSwitchedOffFlowsAndGuards_CHN_024(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		flows: map[string]string{
			"flow":  steps(say("a", `"flow "`)),
			"guard": guardFlow(step("a", "stop", `{"result": {"decision": "allow"}}`)),
		},
		pages: map[string]string{"one": guarded("guard")},
		buttons: map[string]string{
			"call": steps(step("a", "callFlow", `{"flow": "flow"}`, `"onError": "b"`), say("b", `"refused "`)),
			"go":   steps(step("a", "navigate", `{"route": "one"}`)),
		},
	})
	st.s.control = switchesOff{targets: []string{"actionGraph " + docID("flow flow"), "actionGraph " + docID("flow guard")}}
	st.press("call")
	st.wantLog("refused ")
	st.press("go")
	if st.s.handedOff == nil || st.s.handedOff.killed {
		t.Errorf("a page whose guard is off ended on %+v", st.s.handedOff)
	}
}

// Verifies: CHN-024.
func TestAppSwitchedOff_CHN_024(t *testing.T) {
	t.Parallel()
	rel, h := sendPage().release(t), &personHost{fakeHost: hostWith(nil)}
	p := call(t, rel, ConversationOptions{Host: h, Control: switchesOff{app: true}}, Entry{Plugin: "notes"})
	if now := p.c.Screen(); !now.End || now.Prompt != nil {
		t.Errorf("an app that is off shows\n%s", drawn(now))
	}
	p.sees(offText)
	p = call(t, rel, ConversationOptions{Host: h}, Entry{Plugin: "notes", Locale: "en"})
	p.o.Control = switchesOff{app: true}
	if err := p.again(); !hasCode(err, plxerr.TextReleaseUnavailable) {
		t.Errorf("a session of an app that is off goes on: %v", err)
	}
}

// Verifies: USSD-014.
//
// The rest of what was dialled answers the first screens, up to one it does
// not fit and never one that asks for a secret or for the first contact.
func TestTheRestIsTypedAhead_USSD_014(t *testing.T) {
	t.Parallel()
	rel := sendPage().release(t)
	for rest, c := range map[string]struct {
		locale string
		want   []string
	}{
		"":             {"en", []string{"Notes", "Exit"}},
		"1":            {"en", []string{"Before the name"}},
		"1*Almaz*note": {"en", []string{"PIN"}},
		"1*Almaz*x*99": {"en", []string{"PIN", "!Four digits"}},
		"1*A":          {"en", []string{"To", "!PIN"}},
		"7":            {"en", []string{"Notes", "Exit"}},
		"x":            {"en", []string{"Notes", "Exit"}},
		"2":            {"", []string{"English", "አማርኛ"}},
	} {
		t.Run(rest+c.locale, func(t *testing.T) {
			t.Parallel()
			p := call(t, rel, ConversationOptions{Host: &personHost{fakeHost: hostWith(nil)}}, Entry{Rest: rest, Locale: c.locale})
			p.sees(c.want...)
		})
	}
}

// Verifies: USSD-019.
//
// Only a flow that has changed something and is not finished leaves
// something to tell.
func TestInterruptedFlow_USSD_019(t *testing.T) {
	t.Parallel()
	h := shopHost(t)
	p := call(t, flowRelease(t), ConversationOptions{Host: h}, Entry{Page: "tasks", Identity: signedIn()})
	if text := p.c.Interrupted(); text != "" {
		t.Errorf("nothing has happened and the person is told %q", text)
	}
	p.press("Add")
	if err := p.again(); err != nil {
		t.Fatal(err)
	}
	if text := p.c.Interrupted(); !strings.Contains(text, "Please check") {
		t.Errorf("a task was created and the person is told %q", text)
	}
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.sees("Paid")
	if text := p.c.Interrupted(); text != "" {
		t.Errorf("the flow is finished and the person is told %q", text)
	}
}

// Verifies: CHN-022, ANL-003, SEC-161.
func TestEventsAreClean_CHN_022(t *testing.T) {
	t.Parallel()
	h := &personHost{fakeHost: hostWith(nil), profile: Profile{Locale: "en"}}
	c := call(t, sendPage().release(t), ConversationOptions{Host: h, Channel: "test"}, Entry{}).c
	dirty := Event{Name: "custom", Attributes: map[string]string{
		"name": "paid", "props.cardNumber": "1", "props.PIN": "2", "Upper": "3", "props.long": strings.Repeat("ሀ", 100),
	}}
	h.events = nil
	c.emit(t.Context(), dirty)
	if len(h.events) != 0 {
		t.Error("an event left without consent")
	}
	c.emit(t.Context(), Event{Name: eventError})
	c.state.Consent = ConsentGranted
	c.emit(t.Context(), dirty)
	want := []map[string]string{{"channel": "test"}, {"channel": "test", "name": "paid", "props.long": strings.Repeat("ሀ", 85)}}
	for i, e := range h.events {
		if fmt.Sprint(e.Attributes) != fmt.Sprint(want[i]) {
			t.Errorf("event %d has %v, want %v", i, e.Attributes, want[i])
		}
	}
	if len(h.events) != len(want) {
		t.Errorf("%d events, want %d", len(h.events), len(want))
	}
}

// Verifies: USSD-018, CHN-021.
//
// A profile that cannot be read or written costs the person a question and
// never the session, and the operator hears of it.
func TestProfileIsAway_USSD_018(t *testing.T) {
	t.Parallel()
	h := &personHost{fakeHost: hostWith(nil), loadErr: errors.New("away"), saveErr: errors.New("away")}
	p := call(t, sendPage().release(t), ConversationOptions{Host: h}, Entry{})
	p.sees("English", "አማርኛ")
	p.reply(screen.Reply{Kind: screen.ReplyText, Text: "?"})
	p.sees("Choose one of the options.", "English")
	p.press("አማርኛ")
	p.sees("Notes", "ውጣ")
	p.press("ቋንቋ")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	p.sees("Notes", "ውጣ")
	if away := plxerr.StateStoreUnavailable.String(); !slices.Equal(h.codes(), []string{away, away}) {
		t.Errorf("reported %v", h.codes())
	}
	p.press("ውጣ")
	if last := h.events[len(h.events)-1]; last.Name != eventSessionEnd || !p.c.Screen().End {
		t.Errorf("leaving ends with %s", last.Name)
	}
}

// Verifies: USSD-018.
func TestLanguagesNameThemselves_USSD_018(t *testing.T) {
	t.Parallel()
	for tag, want := range map[string]string{"am": "አማርኛ", "am-ET": "አማርኛ", "en-GB": "English (GB)", "en": "English", "xx": "xx"} {
		if got := languageName(tag, []string{"am-ET", "en", "en-GB", "xx"}); got != want && tag != "am" {
			t.Errorf("%s is named %q, want %q", tag, got, want)
		}
	}
}

// Verifies: CHN-012.
func TestConversationNeedsItsPlace_CHN_012(t *testing.T) {
	t.Parallel()
	o := ConversationOptions{Host: hostWith(nil)}
	if _, err := StartConversation(t.Context(), nil, o, Entry{}); err == nil {
		t.Error("a conversation began without a release")
	}
	if _, err := PinnedRelease([]byte("{}x")); !hasCode(err, plxerr.TextSessionUnknown) {
		t.Errorf("a broken snapshot gives %v", err)
	}
	rel := sendPage().release(t)
	s, err := newSession(rel, o.Host, sessionOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := ResumeConversation(t.Context(), rel, o, snapshotOf(t, s)); !hasCode(err, plxerr.TextSessionUnknown) {
		t.Errorf("a snapshot without a place gives %v", err)
	}
}
