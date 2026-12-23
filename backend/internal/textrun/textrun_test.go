// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrun_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/render"
)

// subject is who the person is before they sign in; typed is what they type
// for a sensitive field.
const (
	subject = "number-hash-1"
	typed   = "S3CRETWORD"
	pin     = "4711"
)

// backend is the world around the executor: what the api role serves and
// what the host keeps for the person.
type backend struct {
	releases map[int64]*textrt.Release
	// latest is the release of the channel, and trial the one of a rollout
	// for the person with this hash.
	latest, trial int64
	trialFor      string
	control       controldoc.Document
	callers       []release.Caller

	profile   textrt.Profile
	profileIn []textrt.Profile
	events    []textrt.Event
	ids       int
	// snapshots are what the engine was given to keep.
	snapshots []string
}

func (*backend) now() time.Time { return time.Date(2026, 12, 23, 9, 0, 0, 0, time.UTC) }

func (b *backend) serving(sequence int64) *release.Serving {
	doc := b.control
	return &release.Serving{Release: b.releases[sequence], Sequence: sequence, Control: release.NewControlView(&doc, b.now)}
}

func (b *backend) For(_ context.Context, ref release.Ref, c release.Caller) (*release.Serving, error) {
	if ref != (release.Ref{Organization: "org", App: "a", Environment: "e", Channel: "stable"}) {
		return nil, fmt.Errorf("asked for %+v", ref)
	}
	b.callers = append(b.callers, c)
	if b.trialFor != "" && c.UserHash == b.trialFor {
		return b.serving(b.trial), nil
	}
	return b.serving(b.latest), nil
}

func (b *backend) Pinned(_ context.Context, _ release.Ref, sequence int64) (*release.Serving, error) {
	if b.releases[sequence] == nil {
		return nil, plxerr.New(plxerr.TextReleaseUnavailable, "the release is gone")
	}
	return b.serving(sequence), nil
}

// Host makes the backend the host of every step.
func (b *backend) Host(context.Context, textchan.Scope) (textrt.Host, error) { return b, nil }

func (*backend) Call(context.Context, textrt.Call) (textrt.Response, error) {
	return textrt.Response{}, errors.New("nothing is called")
}

func (*backend) Invoke(context.Context, textrt.Invocation) (json.RawMessage, error) {
	return nil, errors.New("nothing is invoked")
}
func (*backend) Store() textrt.Store                               { return store{} }
func (*backend) SendSMS(context.Context, textrt.TemplateSMS) error { return nil }
func (*backend) VerifyPIN(_ context.Context, secret string) (textrt.Identity, error) {
	return textrt.Identity{Authenticated: secret == pin}, nil
}

func (*backend) Approve(context.Context, textrt.Transaction, string) (textrt.Approval, error) {
	return textrt.Approval{}, errors.New("nothing is approved")
}
func (b *backend) Emit(_ context.Context, e textrt.Event)       { b.events = append(b.events, e) }
func (b *backend) Now() time.Time                               { return b.now() }
func (b *backend) NewID() string                                { b.ids++; return fmt.Sprintf("id-%d", b.ids) }
func (b *backend) Profile() textrt.ProfileStore                 { return b }
func (b *backend) Load(context.Context) (textrt.Profile, error) { return b.profile, nil }
func (b *backend) Save(_ context.Context, p textrt.Profile) error {
	b.profile, b.profileIn = p, append(b.profileIn, p)
	return nil
}

// store has nothing and keeps nothing.
type store struct{}

func (store) Get(context.Context, string, string) (textrt.Record, error)         { return textrt.Record{}, nil }
func (store) Put(context.Context, string, textrt.Record) (int64, error)          { return 1, nil }
func (store) Delete(context.Context, string, string, int64) error                { return nil }
func (store) List(context.Context, string, string, int) ([]textrt.Record, error) { return nil, nil }

// named gives the attribute of every event of a name.
func (b *backend) named(name, attribute string) []string {
	var out []string
	for _, e := range b.events {
		if e.Name == name {
			out = append(out, e.Attributes[attribute])
		}
	}
	return out
}

// channel is a text channel with what a person types for its controls.
type channel struct {
	textchan.Channel
	back, home string
}

// onEveryChannel runs a test over the USSD renderer and over the channel
// that has nothing in common with it (CHN-028).
func onEveryChannel(t *testing.T, f func(t *testing.T, ch channel)) {
	t.Helper()
	ussd, ok := registry.LookupChannel(registry.ChannelUSSD)
	if !ok {
		t.Fatal("there is no USSD channel")
	}
	keys := map[string]string{}
	for _, c := range ussd.Controls {
		keys[c.Name] = c.Key
	}
	t.Run("ussd", func(t *testing.T) { t.Parallel(); f(t, channel{render.New(ussd), keys["back"], keys["home"]}) })
	t.Run("testchan", func(t *testing.T) { t.Parallel(); f(t, channel{testchan.Channel{}, testchan.Back, testchan.Home}) })
}

// watched keeps the snapshots of an executor's runs.
type watched struct {
	textchan.Executor
	b *backend
}

type watchedRun struct {
	textchan.Run
	b *backend
}

func (w watched) Start(ctx context.Context, app, environment string, o textchan.StartOptions, h textrt.Host) (textchan.Run, error) {
	r, err := w.Executor.Start(ctx, app, environment, o, h)
	if err != nil {
		return nil, err //nolint:wrapcheck // It only watches.
	}
	return watchedRun{r, w.b}, nil
}

func (w watched) Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	r, err := w.Executor.Resume(ctx, app, environment, snapshot, h)
	if err != nil {
		return nil, err //nolint:wrapcheck // It only watches.
	}
	return watchedRun{r, w.b}, nil
}

func (r watchedRun) Snapshot() ([]byte, error) {
	data, err := r.Run.Snapshot()
	r.b.snapshots = append(r.b.snapshots, string(data))
	return data, err //nolint:wrapcheck // It only watches.
}

// person is somebody with a phone. Each reply is taken by another instance
// of the server runtime (CHN-012).
type person struct {
	t       testing.TB
	ch      channel
	engines []*textchan.Engine
	session string
	steps   uint64
	now     textchan.Text
}

func newPerson(t testing.TB, ch channel, b *backend) *person {
	t.Helper()
	p := &person{t: t, ch: ch}
	shared := cache.NewMemory(b.now)
	for range 2 {
		x, err := textrun.New(textrun.Options{
			Releases: b, Channel: ch.Key(),
			Service: func(_ context.Context, app, environment string) (textrun.Service, error) {
				return textrun.Service{Ref: release.Ref{Organization: "org", App: app, Environment: environment, Channel: "stable"}, Region: "ET"}, nil
			},
		})
		if err != nil {
			t.Fatal(err)
		}
		p.engines = append(p.engines, textchantest.NewEngine(t, textchan.Options{Channel: ch, Executor: watched{x, b}, Hosts: b, Cache: shared, Now: b.now, Log: slog.New(slog.NewTextHandler(t.Output(), nil))}))
	}
	return p
}

func (p *person) dial(o textchan.StartOptions) {
	p.t.Helper()
	if o.Subject == "" {
		o.Subject = subject
	}
	p.session += "s"
	p.steps = 0
	p.handle(textchan.Contact{Kind: textchan.Begin, Start: o})
}

func (p *person) handle(c textchan.Contact) {
	p.t.Helper()
	p.steps++
	c.Session, c.Organization, c.App, c.Environment, c.Person, c.Sequence = p.session, "o", "a", "e", "p", p.steps
	c.Budget = textchan.Budget{Chars: map[string]int{testchan.Encoding: 900, "gsm7": 900, "ucs2": 900}, Items: 20}
	got, err := p.engines[p.steps%2].Handle(p.t.Context(), c)
	if err != nil {
		p.t.Fatal(err)
	}
	p.now = got
}

func (p *person) types(text string) {
	p.t.Helper()
	p.handle(textchan.Contact{Kind: textchan.Step, Sent: text})
}

// choose types the number of an option.
func (p *person) choose(label string) {
	p.t.Helper()
	m := regexp.MustCompile(`(?m)^(\d+)\W+` + regexp.QuoteMeta(label) + `\W*$`).FindStringSubmatch(p.now.Body)
	if m == nil {
		p.t.Fatalf("there is no option %q on\n%s", label, p.now.Body)
	}
	p.types(m[1])
}

// sees checks what is on the screen, and what is not for a text that begins
// with "!".
func (p *person) sees(texts ...string) {
	p.t.Helper()
	for _, x := range texts {
		absent, not := strings.CutPrefix(x, "!")
		if not == strings.Contains(p.now.Body, absent) {
			p.t.Errorf("%q does not hold for\n%s", x, p.now.Body)
		}
	}
}

func bank(t testing.TB, f fixture) *backend {
	t.Helper()
	f.sequence = 1
	return &backend{releases: map[int64]*textrt.Release{1: f.release(t)}, latest: 1}
}

// Verifies: USSD-014, CHN-007, CHN-008, CHN-010.
func TestDialToTheHomeMenu_USSD_014(t *testing.T) {
	t.Parallel()
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		p := newPerson(t, ch, bank(t, fixture{}))
		p.dial(textchan.StartOptions{})
		// The plugins of the channel in the app's order, each by its label or
		// its name, and no language, for there is one.
		p.sees("Abay Bank", "My money", "Loans", "Exit", "!Maps", "!Language")
		p.choose("My money")
		p.sees("Birr 100", "Send", "Cards")
		p.choose("Send")
		p.sees("To nobody", "Amount")
		p.types(ch.back)
		p.sees("Birr 100")
		p.types(ch.home)
		p.sees("My money", "Loans")
		p.choose("Exit")
		p.sees("Goodbye.")
		if !p.now.End {
			t.Error("the session goes on")
		}
	})
}

// Verifies: USSD-014, CHN-008.
func TestDialIntoAPage_USSD_014(t *testing.T) {
	t.Parallel()
	b := bank(t, fixture{})
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		p := newPerson(t, ch, &backend{releases: b.releases, latest: 1})
		for name, c := range map[string]struct {
			o    textchan.StartOptions
			want []string
		}{
			"plugin":        {textchan.StartOptions{Plugin: "wallet"}, []string{"Birr 100"}},
			"page":          {textchan.StartOptions{Plugin: "wallet", Page: "send", Params: map[string]string{"to": "Almaz"}}, []string{"To Almaz"}},
			"route":         {textchan.StartOptions{Page: "send"}, []string{"To nobody"}},
			"excluded":      {textchan.StartOptions{Page: "cards"}, []string{"Cards", "This is available in the app.", "Send me the link by SMS", "!CARDS"}},
			"guarded":       {textchan.StartOptions{Page: "vault"}, []string{"This is available in the app.", "!VAULT"}},
			"other plugin":  {textchan.StartOptions{Plugin: "maps"}, []string{"This is available in the app.", "!MAPS"}},
			"no such page":  {textchan.StartOptions{Plugin: "wallet", Page: "loans"}, []string{"This is available in the app."}},
			"bad parameter": {textchan.StartOptions{Page: "send", Params: map[string]string{"who": "x"}}, []string{"This is available in the app."}},
		} {
			p.dial(c.o)
			p.sees(c.want...)
			if p.now.End {
				t.Errorf("%s: the session ended", name)
			}
			p.types(ch.home)
			p.sees("My money", "Loans")
		}
	})
}

// Verifies: USSD-018, CHN-021, SEC-161.
//
// The first contact asks for the language, then for consent, and goes on to
// what was dialled. Neither is asked again, on any later day.
func TestFirstContact_USSD_018(t *testing.T) {
	t.Parallel()
	rel := fixture{sequence: 1, consent: true, locales: `["en", "am"]`}.release(t)
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		for _, c := range []struct {
			answer  string
			want    textrt.Consent
			viewing []string
		}{{"አዎ", textrt.ConsentGranted, []string{"send"}}, {"አይ", textrt.ConsentRefused, nil}} {
			b := &backend{releases: map[int64]*textrt.Release{1: rel}, latest: 1}
			p := newPerson(t, ch, b)
			p.dial(textchan.StartOptions{Page: "send", Params: map[string]string{"to": "Almaz", "code": typed}})
			p.sees("English", "አማርኛ", "!To Almaz")
			p.choose("አማርኛ")
			p.sees(c.answer, "!To Almaz")
			p.choose(c.answer)
			p.sees("To Almaz")
			if want := (textrt.Profile{Locale: "am", Consent: c.want}); b.profile != want {
				t.Errorf("the profile is %+v, want %+v", b.profile, want)
			}
			if got := b.named("screen_view", "channel"); len(got) != len(c.viewing) {
				t.Errorf("%d pages were reported for the answer %s", len(got), c.want)
			}
			if got := b.named("session_start", "channel"); !slices.Equal(got, []string{ch.Key()}) {
				t.Errorf("the start was reported on %v", got)
			}
			p.dial(textchan.StartOptions{})
			p.sees("My money", "ቋንቋ")
			p.choose("ቋንቋ")
			p.choose("English")
			p.sees("My money", "Language", "Exit")
			if b.profile.Locale != "en" || b.profile.Consent != c.want {
				t.Errorf("the profile became %+v", b.profile)
			}
			if strings.Contains(strings.Join(b.snapshots, "\n"), typed) {
				t.Error("a sensitive parameter waits in a snapshot")
			}
		}
	})
}

// Verifies: CHN-012, CHN-013.
//
// A session stays on its release, whichever instance takes the reply; the
// next one has the new release. A release that is gone ends the session.
func TestAReleaseInBetween_CHN_013(t *testing.T) {
	t.Parallel()
	releases := map[int64]*textrt.Release{1: fixture{sequence: 1}.release(t), 2: fixture{sequence: 2, balance: "Birr 200"}.release(t)}
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		b := &backend{releases: map[int64]*textrt.Release{1: releases[1], 2: releases[2]}, latest: 1}
		p := newPerson(t, ch, b)
		p.dial(textchan.StartOptions{})
		b.latest = 2
		p.choose("My money")
		p.sees("Birr 100")
		p.dial(textchan.StartOptions{Plugin: "wallet"})
		p.sees("Birr 200")
		delete(b.releases, 2)
		p.types(ch.home)
		if !p.now.End || strings.Contains(p.now.Body, "My money") {
			t.Errorf("the session went on without its release:\n%s", p.now.Body)
		}
	})
}

// Verifies: CHN-023.
//
// A rollout sees the hash of the subject and the country, so that a person
// is in it on every channel or on none.
func TestRolloutBySubject_CHN_023(t *testing.T) {
	t.Parallel()
	b := &backend{
		releases: map[int64]*textrt.Release{1: fixture{sequence: 1}.release(t), 2: fixture{sequence: 2, balance: "Birr 200"}.release(t)},
		latest:   1, trial: 2, trialFor: release.UserHash("number-hash-2"),
	}
	p := newPerson(t, channel{testchan.Channel{}, testchan.Back, testchan.Home}, b)
	p.dial(textchan.StartOptions{Plugin: "wallet"})
	p.sees("Birr 100")
	p.dial(textchan.StartOptions{Plugin: "wallet", Subject: "number-hash-2", Locale: "en"})
	p.sees("Birr 200")
	if want := (release.Caller{UserHash: b.trialFor, Locale: "en", Region: "ET"}); b.callers[1] != want {
		t.Errorf("the release was asked for %+v, want %+v", b.callers[1], want)
	}
}

func offer(weight uint32) controldoc.Allocation {
	return controldoc.Allocation{Key: "offer", Scope: controldoc.ScopeExperimentSubtree, Salt: "offer-1", Variants: []controldoc.AllocationVariant{
		{Name: "control", Control: true, WeightBP: controldoc.BucketCount - weight}, {Name: "bold", WeightBP: weight},
	}}
}

// Verifies: CHN-023, CHN-022.
//
// A variant is drawn for those who agreed, holds for the whole session
// whatever the control document says since, and is reported once.
func TestExperimentIsSticky_CHN_023(t *testing.T) {
	t.Parallel()
	rel := fixture{sequence: 1, consent: true}.release(t)
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		for consent, want := range map[textrt.Consent][2]string{textrt.ConsentGranted: {"Bold offer", "bold"}, textrt.ConsentRefused: {"Plain offer", ""}} {
			b := &backend{releases: map[int64]*textrt.Release{1: rel}, latest: 1, profile: textrt.Profile{Consent: consent}}
			b.control.Experiments = []controldoc.Allocation{offer(controldoc.BucketCount)}
			p := newPerson(t, ch, b)
			p.dial(textchan.StartOptions{Plugin: "loans"})
			p.sees(want[0])
			b.control.Experiments = []controldoc.Allocation{offer(0)}
			p.types(ch.home)
			p.choose("Loans")
			p.sees(want[0])
			if got := strings.Join(b.named("experiment_exposure", "variant"), " "); got != want[1] {
				t.Errorf("%s: the exposures are %q, want %q", consent, got, want[1])
			}
		}
	})
}

// Verifies: CHN-024.
//
// What is switched off in the middle of a session is gone with the next
// reply, whatever that reply was, and its place says so. The rest goes on.
func TestKillInTheMiddle_CHN_024(t *testing.T) {
	t.Parallel()
	rel := fixture{sequence: 1}.release(t)
	const sendPage, off = "01f0c450-6c00-7000-8000-000000000012", "This is switched off at the moment."
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		b := &backend{releases: map[int64]*textrt.Release{1: rel}, latest: 1}
		p := newPerson(t, ch, b)
		kill := func(s ...controldoc.KillSwitch) { b.control.KillSwitches = s }
		p.dial(textchan.StartOptions{Plugin: "wallet"})
		p.choose("Send")
		p.types("25")
		p.sees("Word")
		kill(controldoc.KillSwitch{Scope: controldoc.ScopePage, Target: sendPage})
		p.types(typed)
		p.sees("Send", off, "!Word", "!Send me the link")
		p.types(ch.back)
		p.sees("Birr 100")
		p.choose("Send")
		p.sees(off)
		kill(controldoc.KillSwitch{Scope: controldoc.ScopePlugin, Target: "wallet"})
		p.types(ch.home)
		p.sees("Loans", "!My money")
		p.dial(textchan.StartOptions{Plugin: "wallet"})
		p.sees(off, "!Birr 100")
		kill()
		p.types(ch.home)
		p.choose("My money")
		p.sees("Birr 100")
	})
}

// Verifies: CHN-022, ANL-003, SEC-092.
//
// Neither the value of a sensitive field nor a PIN reaches a snapshot, an
// event or a screen, and every event says the channel.
func TestSecretsStayInTheReply_CHN_022(t *testing.T) {
	t.Parallel()
	rel := fixture{sequence: 1, consent: true}.release(t)
	onEveryChannel(t, func(t *testing.T, ch channel) {
		t.Helper()
		b := &backend{releases: map[int64]*textrt.Release{1: rel}, latest: 1, profile: textrt.Profile{Consent: textrt.ConsentGranted}}
		p := newPerson(t, ch, b)
		p.dial(textchan.StartOptions{Page: "send", Params: map[string]string{"to": "Almaz", "code": typed}})
		p.types("25")
		p.types(typed) // The only button takes it at once.
		p.sees("Sure?", "!"+typed)
		p.types(pin)
		p.sees("It was sent", "!"+typed)
		if got := b.named("custom", "props.to"); !slices.Equal(got, []string{"Almaz"}) {
			t.Errorf("the app's own event says %v", got)
		}
		if got := b.named("action_run", "result"); !slices.Contains(got, "ok") {
			t.Errorf("the runs ended with %v", got)
		}
		for _, e := range b.events {
			if e.Attributes["channel"] != ch.Key() {
				t.Errorf("%s has the channel %q", e.Name, e.Attributes["channel"])
			}
		}
		for _, text := range append(b.snapshots, fmt.Sprintf("%+v", b.events)) {
			if strings.Contains(text, typed) || strings.Contains(text, pin) {
				t.Fatal("a secret is in a snapshot or an event")
			}
		}
	})
}

// Verifies: CHN-013.
func TestNewNeedsItsParts_CHN_013(t *testing.T) {
	t.Parallel()
	if _, err := textrun.New(textrun.Options{}); err == nil {
		t.Error("an executor without releases was made")
	}
}
