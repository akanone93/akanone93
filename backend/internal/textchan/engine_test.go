// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan_test

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/cache/cachetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// letters is a channel unlike the test channel: one line, choices by letter,
// no parts and no limits.
type letters struct{}

func (letters) Key() string { return "letters" }

func (letters) Render(s screen.Screen, _ int, _ textchan.Budget) (textchan.Text, error) {
	words := []string{s.Title, s.Error}
	for _, b := range s.Body {
		words = append(words, b.Text)
	}
	if s.Prompt != nil {
		words = append(words, s.Prompt.Label)
		for i, c := range s.Prompt.Choices {
			words = append(words, string(rune('a'+i))+") "+c.Label)
		}
	}
	return textchan.Text{Body: strings.Join(words, " / "), Encoding: "any", End: s.End}, nil
}

func (letters) Parse(s screen.Screen, _ int, _ textchan.Budget, sent string) textchan.Input {
	switch {
	case s.Prompt == nil:
		return textchan.Input{Reply: &screen.Reply{Kind: screen.ReplyContinue}}
	case s.Prompt.Kind != screen.PromptChoice:
		return textchan.Input{Reply: &screen.Reply{Kind: screen.ReplyText, Text: sent}}
	case len(sent) == 1 && int(sent[0]-'a') < len(s.Prompt.Choices):
		return textchan.Input{Reply: &screen.Reply{Kind: screen.ReplyChoice, Index: int(sent[0] - 'a')}}
	}
	return textchan.Input{Invalid: true}
}

// TestSuite_CHN_012_CHN_014_CHN_028 runs the session suite on two channels
// that have nothing in common, in memory and on a server.
//
// Verifies: CHN-012, CHN-014, CHN-028.
func TestSuite_CHN_012_CHN_014_CHN_028(t *testing.T) {
	t.Parallel()
	onTest := textchantest.Setup{
		Channel: testchan.Channel{},
		Budget:  textchan.Budget{Chars: map[string]int{testchan.Encoding: 80}},
		Conversation: []textchantest.Exchange{
			{Want: "2=Transfer"},
			{Sent: "1", Want: "B:Term 4"},
			{Sent: "next", Want: "B:Term 5"},
			{Sent: "back", Want: "2=Transfer"},
			{Sent: "3", Want: "E:This answer is not valid"},
			{Sent: "2", Want: "P:Amount"},
			{Sent: "x", Want: "E:Only digits"},
			{Sent: "50", Want: "P:PIN"},
			{Sent: pin, Want: "B:Sent 50"},
		},
	}
	onLetters := textchantest.Setup{
		Channel: letters{},
		Conversation: []textchantest.Exchange{
			{Want: "b) Transfer"},
			{Sent: "a", Want: "Term 12"},
			{Sent: "ok", Want: "b) Transfer"},
			{Sent: "z", Want: "not valid"},
			{Sent: "b", Want: "Amount"},
			{Sent: "50", Want: "PIN"},
			{Sent: pin, Want: "Sent 50"},
		},
	}
	onServer := onTest
	onServer.NewCache = func(t *testing.T) textchan.Cache {
		v, err := cache.NewValkey(cachetest.Start(t).URL)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = v.Close() })
		return v
	}
	for name, s := range map[string]textchantest.Setup{"test": onTest, "letters": onLetters, "test on a server": onServer} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			textchantest.Run(t, s)
		})
	}
}

// TestRepeatedDeliveries_CHN_014 delivers each contact many times at once to
// two instances: one runs it and all get its text.
//
// Verifies: CHN-014.
func TestRepeatedDeliveries_CHN_014(t *testing.T) {
	t.Parallel()
	for _, numbered := range []bool{true, false} {
		app := &textchantest.App{Before: func(context.Context, string, screen.Reply) error {
			time.Sleep(30 * time.Millisecond)
			return nil
		}}
		a := newBench(t, app, nil)
		other := textchantest.NewEngine(t, textchan.Options{Channel: testchan.Channel{}, Executor: app, Cache: a.cache, Now: a.clock.now})
		for i, c := range []textchan.Contact{begin("s"), step("s", 2, "2"), step("s", 3, "50"), step("s", 4, pin)} {
			if !numbered {
				c.Sequence = 0
			}
			texts := make([]textchan.Text, 50)
			var wg sync.WaitGroup
			for n := range texts {
				wg.Go(func() {
					e := a.Engine
					if n%2 == 1 {
						e = other
					}
					var err error
					if texts[n], err = e.Handle(t.Context(), c); err != nil {
						t.Errorf("contact %d: %v", i, err)
					}
				})
			}
			wg.Wait()
			if len(slices.Compact(texts)) != 1 {
				t.Fatalf("contact %d: the deliveries got different texts", i)
			}
		}
		if app.Starts() != 1 || app.Replied() != "menu amount pin" {
			t.Fatalf("%d runs started and took replies on %q", app.Starts(), app.Replied())
		}
	}
}

// TestLateAndEqualReplies_CHN_014 tells a repeated delivery from a new reply:
// by its number, and without numbers by the reply and the time.
//
// Verifies: CHN-014.
func TestLateAndEqualReplies_CHN_014(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.toPIN("s")
	b.sees(step("s", 2, "2"), "P:PIN", 0)
	b.sees(begin("s"), "P:PIN", 0)
	if b.app.Replied() != "menu amount" {
		t.Fatalf("replies on %q", b.app.Replied())
	}
	// "1" opens the terms. The same reply is a repeated delivery at first and,
	// once a gateway would not retry any more, a new one, which leads back.
	b.sees(begin("u"), "1=Terms", 0)
	b.sees(step("u", 0, "1"), "B:Term 1", 0)
	b.clock.advance(9 * time.Second)
	b.sees(step("u", 0, "1"), "B:Term 1", 0)
	starts := len(b.hosts.Scopes())
	b.clock.advance(time.Second)
	b.sees(step("u", 0, "1"), "1=Terms", 0)
	if len(b.hosts.Scopes()) != starts+1 {
		t.Fatal("a new reply did not reach the run")
	}
}

// TestScope_CHN_014 shows that hosts get a name for the step that repeats
// with it and gives away nothing.
//
// Verifies: CHN-014.
func TestScope_CHN_014(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.toPIN("gateway-session")
	scopes := b.hosts.Scopes()
	for i, s := range scopes {
		want := textchan.Scope{Organization: "o", App: "a", Environment: "e", Person: "person-1", Session: scopes[0].Session, Step: uint64(i) + 1} //nolint:gosec // an index
		if s != want || s.Session == "" || strings.Contains(s.Session, "gateway") {
			t.Fatalf("step %d has the scope %+v", i, s)
		}
	}
}

// TestReleasePinning_CHN_013 publishes a release in the middle of a session.
//
// Verifies: CHN-013.
func TestReleasePinning_CHN_013(t *testing.T) {
	t.Parallel()
	app := &textchantest.App{}
	app.Publish(7)
	b := newBench(t, app, nil)
	b.sees(begin("s"), "T:Bank 7", 0)
	app.Publish(8)
	b.sees(step("s", 2, "2"), "T:Bank 7", 0)
	b.sees(begin("next"), "T:Bank 8", 0)

	// An executor that resumes on another release is not followed.
	moved := textchantest.NewEngine(t, textchan.Options{Channel: testchan.Channel{}, Executor: upgrading{app}, Cache: b.cache, Now: b.clock.now, Log: b.logs.logger()})
	got, err := moved.Handle(t.Context(), step("next", 2, "2"))
	if err != nil || !got.End || !strings.Contains(got.Body, notice(textchan.NoticeUnavailable)) {
		t.Fatalf("got %+v, %v", got, err)
	}
	if !strings.Contains(b.logs.String(), "PLX-4502") {
		t.Fatalf("the log does not name the reason: %s", b.logs)
	}
}

// upgrading resumes every session on a release of its own.
type upgrading struct{ textchan.Executor }

type upgraded struct{ textchan.Run }

func (upgraded) Release() int64 { return 99 }

func (u upgrading) Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	r, err := u.Executor.Resume(ctx, app, environment, snapshot, h)
	return upgraded{r}, err
}

// TestReplacedSession_CHN_031_USSD_019 begins a second session of the person:
// the first ends, says so on its next reply, and what it left unfinished is
// told.
//
// Verifies: CHN-031, USSD-019.
func TestReplacedSession_CHN_031_USSD_019(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.toPIN("old")
	stranger := begin("stranger")
	stranger.Person = "person-2"
	b.sees(stranger, "1=Terms", 0)
	elsewhere := begin("new")
	elsewhere.Environment = "staging"
	b.sees(elsewhere, "1=Terms", 0)

	b.sees(step("old", 4, pin), notice(textchan.NoticeReplaced), plxerr.TextSessionReplaced)
	b.sees(step("old", 3, "50"), notice(textchan.NoticeReplaced), plxerr.TextSessionReplaced)
	if b.app.Replied() != "menu amount" {
		t.Fatalf("the replaced session went on: %q", b.app.Replied())
	}
	elsewhere.Kind, elsewhere.Sequence, elsewhere.Sent = textchan.Step, 2, "2"
	b.sees(elsewhere, "P:Amount", 0)
	stranger.Kind, stranger.Sequence, stranger.Sent = textchan.Step, 2, "2"
	b.sees(stranger, "P:Amount", 0)
	b.told(textchantest.Unfinished("50"))
	if sent := b.results.Sent()[0]; sent.Person != "person-1" || sent.Environment != "e" || sent.App != "a" || sent.Organization != "o" {
		t.Fatalf("the result went to %+v", sent)
	}
}

// TestEndedWhileRunning_CHN_031_USSD_019 ends a session from outside while a
// step of it runs. The step loses, and only the step tells what is left
// unfinished: it alone knows.
//
// Verifies: CHN-031, USSD-019.
func TestEndedWhileRunning_CHN_031_USSD_019(t *testing.T) {
	t.Parallel()
	another := begin("s2")
	another.Sequence = 5
	tests := []struct {
		name string
		page string
		by   textchan.Contact
		want textchan.NoticeKind
		code plxerr.Code
		told []string
	}{
		{"the person hangs up", textchantest.PageAmount, over("s", textchan.End), textchan.NoticeExpired, plxerr.TextSessionUnknown, []string{textchantest.Unfinished("50")}},
		{"the person dials again", textchantest.PageAmount, another, textchan.NoticeReplaced, plxerr.TextSessionReplaced, []string{textchantest.Unfinished("50")}},
		{"it hangs up on the last step", textchantest.PagePIN, over("s", textchan.Abort), textchan.NoticeExpired, plxerr.TextSessionUnknown, []string{}},
		{"it hangs up on the beginning", "", over("s", textchan.End), textchan.NoticeExpired, plxerr.TextSessionUnknown, []string{}},
		{"it dials twice at once", "", another, textchan.NoticeReplaced, plxerr.TextSessionReplaced, []string{}},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			var b *bench
			var once sync.Once
			app := &textchantest.App{}
			app.Before = func(ctx context.Context, page string, _ screen.Reply) error {
				if page == tt.page {
					once.Do(func() {
						if _, err := b.Handle(ctx, tt.by); err != nil {
							t.Errorf("%s: %v", tt.by.Kind, err)
						}
					})
				}
				return nil
			}
			b = newBench(t, app, nil)
			contacts := []textchan.Contact{begin("s"), step("s", 2, "2"), step("s", 3, "50"), step("s", 4, pin)}
			at := slices.Index([]string{"", textchantest.PageMenu, textchantest.PageAmount, textchantest.PagePIN}, tt.page)
			for _, c := range contacts[:at] {
				b.sees(c, "", 0)
			}
			last := contacts[at]
			b.sees(last, notice(tt.want), tt.code)
			b.sees(last, notice(tt.want), tt.code)
			b.told(tt.told...)
		})
	}
}

// TestInterrupted_USSD_019 ends sessions between steps.
//
// Verifies: USSD-019.
func TestInterrupted_USSD_019(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.sees(begin("calm"), "1=Terms", 0)
	b.sees(over("calm", textchan.End), "", 0)
	b.toPIN("critical")
	unnamed := over("critical", textchan.Abort)
	unnamed.Person = ""
	b.sees(unnamed, "", 0)
	b.sees(over("critical", textchan.End), "", 0)
	b.sees(step("critical", 4, pin), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
	b.told(textchantest.Unfinished("50"))

	// A session that came to its end left nothing, and a sender that fails
	// fails alone.
	b.toPIN("done")
	b.sees(step("done", 4, pin), "Sent 50", 0)
	b.sees(over("done", textchan.End), "", 0)
	b.told(textchantest.Unfinished("50"))
	b.results.Err = errors.New("cannot send to +251911000000")
	b.toPIN("late")
	b.sees(over("late", textchan.End), "", 0)
	textchantest.Drain(t, b.Engine)
	if log := b.logs.String(); !strings.Contains(log, "could not be sent") || strings.Contains(log, "+251") {
		t.Fatalf("log: %s", log)
	}
}

// budgets are short enough to wait for and long enough for a busy machine.
var budgets = map[limits.Key]int64{limits.UssdResponseBudget: 1000, limits.UssdAPIBudget: 1, limits.ActionRunTimeout: 2500}

// TestSlowCall_CHN_020 lets a call outlive the budget under both policies.
//
// Verifies: CHN-020, USSD-019.
func TestSlowCall_CHN_020(t *testing.T) {
	t.Parallel()
	errUpstream := errors.New("no answer for PIN " + pin)
	waits := func(ctx context.Context) error { <-ctx.Done(); return ctx.Err() }
	tests := []struct {
		name  string
		bySMS bool
		slow  func(ctx context.Context) error
		want  string
		told  []string
	}{
		{"detached and done", true, func(context.Context) error { time.Sleep(1200 * time.Millisecond); return nil }, notice(textchan.NoticeMessageFollows), []string{"Sent 50"}},
		{"detached and failed", true, func(context.Context) error { time.Sleep(1200 * time.Millisecond); return errUpstream }, notice(textchan.NoticeMessageFollows), []string{textchantest.Unfinished("50")}},
		{"detached and panicked", true, func(context.Context) error { time.Sleep(1200 * time.Millisecond); panic(errUpstream) }, notice(textchan.NoticeMessageFollows), []string{textchantest.Unfinished("50")}},
		{"detached until the run's timeout", true, waits, notice(textchan.NoticeMessageFollows), []string{textchantest.Unfinished("50")}},
		{"detached and deaf", true, func(context.Context) error { time.Sleep(3500 * time.Millisecond); return nil }, notice(textchan.NoticeMessageFollows), []string{textchantest.Unfinished("50")}},
		{"cancelled", false, waits, notice(textchan.NoticeError), []string{textchantest.Unfinished("50")}},
		{"cancelled and deaf", false, func(context.Context) error { time.Sleep(1500 * time.Millisecond); return errUpstream }, notice(textchan.NoticeError), []string{textchantest.Unfinished("50")}},
		{"cancelled when it was done", false, func(ctx context.Context) error { <-ctx.Done(); return nil }, "Sent 50", []string{}},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			app := &textchantest.App{FinishBySMS: tt.bySMS, Before: func(ctx context.Context, page string, _ screen.Reply) error {
				if page == textchantest.PagePIN {
					return tt.slow(ctx)
				}
				return nil
			}}
			b := newBench(t, app, budgets)
			b.toPIN("s")
			started := time.Now()
			got := b.sees(step("s", 4, pin), tt.want, 0)
			if took := time.Since(started); took > 2*time.Second {
				t.Errorf("the answer took %v", took)
			}
			if !got.End {
				t.Error("the session goes on")
			}
			if again := b.sees(step("s", 4, pin), tt.want, 0); again != got {
				t.Error("the repeated delivery got another text")
			}
			b.sees(step("s", 5, "1"), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
			b.told(tt.told...)
			if app.Replied() != "menu amount pin" {
				t.Errorf("replies on %q", app.Replied())
			}
			log := b.logs.String()
			if !strings.Contains(log, "PLX-4511") || strings.Contains(log, pin) {
				t.Errorf("log: %s", log)
			}
		})
	}
}

// TestDeadline_CHN_020 has a gateway that waits for less than the budgets.
//
// Verifies: CHN-020, USSD-019.
func TestDeadline_CHN_020(t *testing.T) {
	t.Parallel()
	hold := make(chan struct{})
	app := &textchantest.App{Before: func(_ context.Context, page string, _ screen.Reply) error {
		if page == textchantest.PageMenu {
			<-hold
		}
		return nil
	}}
	b := newBench(t, app, nil)
	b.sees(begin("s"), "1=Terms", 0)
	c := step("s", 2, "2")
	c.Deadline = b.clock.now()
	b.sees(c, notice(textchan.NoticeError), plxerr.ResponseBudgetExceeded)
	if app.Replied() != "" {
		t.Fatal("a contact without time was run")
	}
	first := make(chan textchan.Text)
	go func() {
		text, _ := b.Handle(t.Context(), step("s", 2, "2"))
		first <- text
	}()
	for app.Replied() == "" {
		time.Sleep(time.Millisecond)
	}
	// The same step again, from a gateway that does not wait for the first.
	c.Deadline = b.clock.now().Add(100 * time.Millisecond)
	b.sees(c, notice(textchan.NoticeError), plxerr.ResponseBudgetExceeded)
	close(hold)
	if text := <-first; !strings.Contains(text.Body, "P:Amount") {
		t.Fatalf("the first delivery got %q", text.Body)
	}
}

// TestDrain_CHN_020 waits for a run that nobody else waits for.
//
// Verifies: CHN-020.
func TestDrain_CHN_020(t *testing.T) {
	t.Parallel()
	hold := make(chan struct{})
	app := &textchantest.App{FinishBySMS: true, Before: func(_ context.Context, page string, _ screen.Reply) error {
		if page == textchantest.PagePIN {
			<-hold
		}
		return nil
	}}
	b := newBench(t, app, map[limits.Key]int64{limits.UssdResponseBudget: 800, limits.UssdAPIBudget: 1})
	b.toPIN("s")
	b.sees(step("s", 4, pin), notice(textchan.NoticeMessageFollows), 0)
	ctx, cancel := context.WithTimeout(t.Context(), 20*time.Millisecond)
	defer cancel()
	if err := b.Drain(ctx); !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("Drain returned %v while a run was at work", err)
	}
	close(hold)
	b.told("Sent 50")
}

// TestHangUp_CHN_014 has the gateway give up its request while the step runs;
// the delivery after it finds the text.
//
// Verifies: CHN-014.
func TestHangUp_CHN_014(t *testing.T) {
	t.Parallel()
	ctx, hangUp := context.WithCancel(t.Context())
	type key struct{}
	app := &textchantest.App{Before: func(run context.Context, page string, _ screen.Reply) error {
		if page == textchantest.PageMenu {
			hangUp()
			if run.Value(key{}) != "trace" {
				t.Error("the run lost the values of the request")
			}
		}
		return run.Err()
	}}
	b := newBench(t, app, nil)
	b.sees(begin("s"), "1=Terms", 0)
	if _, err := b.Handle(context.WithValue(ctx, key{}, "trace"), step("s", 2, "2")); err != nil {
		t.Fatal(err)
	}
	b.sees(step("s", 2, "2"), "P:Amount", 0)
	if app.Replied() != "menu" {
		t.Fatalf("replies on %q", app.Replied())
	}
}

// TestFailedRun_CHN_020 has the executor fail and panic with what the person
// typed. The session ends with a text, and the words are nowhere.
//
// Verifies: CHN-020, SEC-092.
func TestFailedRun_CHN_020(t *testing.T) {
	t.Parallel()
	fails := map[string]func(r screen.Reply) error{
		"error":        func(r screen.Reply) error { return fmt.Errorf("refused %s", r.Text) },
		"coded error":  func(r screen.Reply) error { return plxerr.New(plxerr.StepBudgetExceeded, "at %s", r.Text) },
		"panic":        func(r screen.Reply) error { panic("cannot use " + r.Text) },
		"nil function": func(screen.Reply) error { var f func() error; return f() },
	}
	want := map[string]string{"error": "type=", "coded error": "PLX-4512", "panic": "panic=string", "nil function": "panic=runtime."}
	for name, fail := range fails {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			app := &textchantest.App{Before: func(_ context.Context, page string, r screen.Reply) error {
				if page == textchantest.PagePIN {
					return fail(r)
				}
				return nil
			}}
			b := newBench(t, app, nil)
			b.toPIN("s")
			got := b.sees(step("s", 4, pin), notice(textchan.NoticeError), 0)
			b.sees(step("s", 4, pin), got.Body, 0)
			b.told(textchantest.Unfinished("50"))
			if log := b.logs.String(); strings.Contains(log, pin) || !strings.Contains(log, want[name]) {
				t.Errorf("log: %s", log)
			}
		})
	}
	// A run that does not start leaves a text too.
	b := newBench(t, &textchantest.App{Before: func(context.Context, string, screen.Reply) error {
		return plxerr.New(plxerr.TextReleaseUnavailable, "no release")
	}}, nil)
	c := begin("s")
	c.Start.Locale = "am-ET"
	b.sees(c, textchan.Notice(textchan.NoticeUnavailable, "am"), 0)
	b.sees(c, textchan.Notice(textchan.NoticeUnavailable, "am"), 0)
	if b.app.Starts() != 1 {
		t.Errorf("%d starts", b.app.Starts())
	}
}

// TestScreensPerSession_CHN_012 ends a session that goes on for ever.
//
// Verifies: CHN-012.
func TestScreensPerSession_CHN_012(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, map[limits.Key]int64{limits.UssdScreensPerSession: 3})
	b.toPIN("s")
	b.sees(step("s", 4, pin), notice(textchan.NoticeExpired), 0)
	b.told(textchantest.Unfinished("50"))
	if b.app.Replied() != "menu amount" {
		t.Fatalf("replies on %q", b.app.Replied())
	}
}

// TestLimitsOfAContact_LIM_002 answers the sessions of two apps with one
// engine. A contact with limits of its app has those, and the other has the
// engine's.
//
// Verifies: LIM-002, CHN-012.
func TestLimitsOfAContact_LIM_002(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	of := func(c textchan.Contact, key limits.Key, value int64) textchan.Contact {
		set, err := limits.Defaults().Tighten(key, limits.ScopeApp, value)
		if err != nil {
			t.Fatal(err)
		}
		c.App, c.Limits = "tight", set
		return c
	}
	b.sees(of(begin("s"), limits.UssdScreensPerSession, 1), "2=Transfer", 0)
	b.sees(begin("s"), "2=Transfer", 0)
	b.sees(of(step("s", 2, "2"), limits.UssdScreensPerSession, 1), notice(textchan.NoticeExpired), 0)
	b.sees(step("s", 2, "2"), "P:Amount", 0)

	b.sees(of(begin("t"), limits.UssdSessionLifetime, 30_000), "2=Transfer", 0)
	b.clock.advance(30 * time.Second)
	b.sees(of(step("t", 2, "2"), limits.UssdSessionLifetime, 30_000), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
	b.sees(step("s", 3, "50"), "P:PIN", 0)

	b.sees(of(begin("u"), limits.UssdSessionStateBytes, 1), notice(textchan.NoticeUnavailable), plxerr.TextSessionStateUnavailable)
}

// TestMetrics_USSD_019 reads the series after sessions that ended in several
// ways. No label names an app or a person.
//
// Verifies: USSD-019, SEC-092.
func TestMetrics_USSD_019(t *testing.T) {
	t.Parallel()
	reg := prometheus.NewRegistry()
	shared := textchan.Options{Channel: testchan.Channel{}, Registerer: reg}
	b := &bench{Engine: textchantest.NewEngine(t, shared), t: t}
	shared.Channel = letters{}
	textchantest.NewEngine(t, shared)
	b.toPIN("a")
	b.sees(step("a", 4, pin), "Sent", 0)
	b.sees(begin("b"), "", 0)
	b.sees(begin("c"), "", 0)
	b.sees(over("c", textchan.End), "", 0)
	families, err := reg.Gather()
	if err != nil {
		t.Fatal(err)
	}
	got := map[string]float64{}
	for _, f := range families {
		for _, m := range f.GetMetric() {
			name := strings.TrimPrefix(f.GetName(), "plux_text_")
			for _, l := range m.GetLabel() {
				if l.GetName() != "channel" && l.GetName() != "reason" {
					t.Errorf("%s has the label %s", f.GetName(), l.GetName())
				}
				name += " " + l.GetValue()
			}
			got[name] = m.GetCounter().GetValue() + float64(m.GetHistogram().GetSampleCount())
		}
	}
	for name, want := range map[string]float64{
		"sessions_begun_total test": 3, "sessions_begun_total letters": 0,
		"sessions_ended_total test completed": 1, "sessions_ended_total test replaced": 1, "sessions_ended_total test ended": 1,
		"step_duration_seconds test": 6, "detached_runs test": 0,
	} {
		if v, ok := got[name]; !ok || v != want {
			t.Errorf("%s is %v, %v, want %v", name, v, ok, want)
		}
	}
	if _, err := textchan.New(textchan.Options{}); err == nil {
		t.Error("an engine without parts was made")
	}
	if text, err := b.Handle(t.Context(), textchan.Contact{Kind: 9}); err == nil || !text.End {
		t.Errorf("an unknown kind of contact: %+v, %v", text, err)
	}
}
