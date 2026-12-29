// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/render"
)

// DefaultProfile is the profile that keeps the registry's budgets.
const DefaultProfile = "simulator"

// ProfileOf finds a gateway profile, the default one for an empty ID
// (PLX-9500).
func ProfileOf(id string) (profile.Profile, error) {
	if id == "" {
		id = DefaultProfile
	}
	all, err := profile.Load()
	if err != nil {
		return profile.Profile{}, fmt.Errorf("simulator: read the gateway profiles: %w", err)
	}
	ids := make([]string, 0, len(all))
	for _, p := range all {
		if p.ID == id {
			return p, nil
		}
		ids = append(ids, p.ID)
	}
	return profile.Profile{}, plxerr.New(plxerr.SimulatorProfileInvalid, "there is no gateway profile with this name; the profiles are %v", ids)
}

// Project is what an App plays.
type Project struct {
	// ID is the caller's name of the app; the simulator only keeps it.
	ID string
	// Result is a compilation in development mode without errors: only such
	// bundles carry the design-time values.
	Result *compiler.Result
	// Environment is the key of the environment whose values the app reads.
	Environment string
	// Sequence is the release that Result stands for, zero for a draft.
	Sequence int64
	Profile  profile.Profile
	// Locale is the person's language, empty for one who has chosen none.
	Locale string
	// Limits are those in force for the app.
	Limits limits.Set
	// Now is the clock; nil for the real one.
	Now func() time.Time
}

// release opens the bundles of the project as an executor reads them.
func (p Project) release() (*textrt.Release, error) {
	if p.Result == nil || p.Result.App == nil {
		return nil, errors.New("simulator: the project was not compiled")
	}
	src := textrt.Source{
		App:      textrt.Bundle{Hash: p.Result.App.Hash, Data: p.Result.App.Data},
		Sequence: p.Sequence, Environment: p.Environment,
	}
	for _, b := range p.Result.Plugins {
		src.Plugins = append(src.Plugins, textrt.Bundle{Key: b.Key, Hash: b.Hash, Data: b.Data})
	}
	// This build compiled the bundles, so it has what they need.
	rel, err := textrt.Open(src, textrt.Options{Limits: p.Limits, Features: func(string) bool { return true }})
	if err != nil {
		return nil, fmt.Errorf("simulator: open the project: %w", err)
	}
	return rel, nil
}

// budgetOf is the room of a screen: the registry's limits, lowered to what
// the operator's profile allows (USSD-016).
func budgetOf(set limits.Set, own profile.Limits) textchan.Budget {
	out := textchan.Budget{Chars: map[string]int{}, Items: int(set.Get(limits.UssdMenuItemsPerScreen))}
	ch, _ := registry.LookupChannel(registry.ChannelUSSD)
	for _, e := range ch.Encodings {
		out.Chars[e.Name] = int(set.Get(limits.Key(e.Limit)))
		lower := map[limits.Key]int{limits.UssdScreenCharsGsm: own.CharsGsm, limits.UssdScreenCharsUnicode: own.CharsUcs2}[limits.Key(e.Limit)]
		if lower > 0 {
			out.Chars[e.Name] = min(out.Chars[e.Name], lower)
		}
	}
	return out
}

// Screen is what the phone shows after a step, and what a developer wants to
// know about it.
type Screen struct {
	Text string
	// Prompt is what the screen asks for; zero when it only informs.
	Prompt screen.PromptKind
	End    bool
	// Encoding is a name of the channel's encodings, Characters what the text
	// takes of it and Allowed what the operator has room for (USSD-016).
	Encoding            string
	Characters, Allowed int
	// Part counts the parts of a screen that is too long for one from zero;
	// More says that another follows.
	Part int
	More bool
	// Back and Home are the replies of the same names, empty when they lead
	// nowhere.
	Back, Home string
	Place      textrt.Place
	LeftOut    []textrt.LeftOut
	// Traces are the runs of this step without sensitive values (ACT-031),
	// and Problems the codes of what went wrong.
	Traces   []textrt.RunTrace
	Problems []string
}

// Secret reports whether the screen asks for a PIN or another secret, which
// a phone shows while it is typed (USSD-039).
func (s Screen) Secret() bool { return !s.End && s.Prompt == screen.PromptSecret }

// App answers the simulated operator with the screens of a project. It plays
// one session at a time.
type App struct {
	project Project
	release *textrt.Release
	engine  *textchan.Engine
	budget  textchan.Budget
	keys    map[string]string

	mu   sync.Mutex
	rest string
	now  Screen
	// traces and problems are those of the step that runs.
	traces   []textrt.RunTrace
	problems []string
}

var _ Driver = (*App)(nil)

// NewApp prepares a project for a session.
func NewApp(p Project) (*App, error) {
	if p.Limits.IsZero() {
		p.Limits = limits.Defaults()
	}
	if p.Now == nil {
		p.Now = time.Now
	}
	rel, err := p.release()
	if err != nil {
		return nil, err
	}
	ch, ok := registry.LookupChannel(registry.ChannelUSSD)
	if !ok {
		return nil, errors.New("simulator: the registry has no USSD channel")
	}
	a := &App{project: p, release: rel, budget: budgetOf(p.Limits, p.Profile.Limits), keys: map[string]string{}}
	for _, c := range ch.Controls {
		a.keys[c.Name] = c.Key
	}
	key := make([]byte, 32) //nolint:mnd // The size of a session key.
	if _, err := rand.Read(key); err != nil {
		return nil, fmt.Errorf("simulator: make a session key: %w", err)
	}
	a.engine, err = textchan.New(textchan.Options{
		Channel: render.New(ch), Executor: executor{a}, Cache: cache.NewMemory(p.Now), Keys: sessionKey(key),
		Hosts: hosts{newWorld(p.Now)}, Results: nowhere{}, Limits: p.Limits, Now: p.Now, Log: slog.New(codes(a.problem)),
	})
	if err != nil {
		return nil, fmt.Errorf("simulator: make the session engine: %w", err)
	}
	return a, nil
}

// HandleUSSD answers an event. The engine's own notice stands for a step
// that failed, as it does for a person; Screen says what the reason was.
func (a *App) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	c := textchan.Contact{
		Session: e.Session, Organization: "simulator", App: a.release.AppID(), Environment: a.project.Environment,
		Sequence: e.Sequence, Sent: e.Text, Start: textchan.StartOptions{Locale: a.project.Locale}, Budget: a.budget,
	}
	kinds := map[adapter.EventKind]textchan.Kind{
		adapter.EventBegin: textchan.Begin, adapter.EventContinue: textchan.Step, adapter.EventEnd: textchan.End, adapter.EventAbort: textchan.Abort,
	}
	c.Kind = kinds[e.Kind]
	a.mu.Lock()
	a.rest, a.now, a.traces, a.problems = e.SubCode, Screen{}, nil, nil
	a.mu.Unlock()
	text, err := a.engine.Handle(ctx, c)
	if c.Kind != textchan.Begin && c.Kind != textchan.Step {
		if err != nil {
			return adapter.Reply{}, fmt.Errorf("simulator: end the session: %w", err)
		}
		return adapter.Reply{End: true}, nil
	}
	if text.Body == "" && err != nil {
		return adapter.Reply{}, fmt.Errorf("simulator: answer the step: %w", err)
	}
	if code, ok := plxerr.CodeOf(err); ok {
		a.problem(code.String())
	}
	a.finish(text)
	out := adapter.Reply{Text: text.Body, End: text.End}
	if text.Encoding == encodingUCS2 {
		out.Encoding = adapter.EncodingUCS2
	}
	return out, nil
}

// encodingUCS2 is the name of the wide encoding in the registry.
const encodingUCS2 = "ucs2"

// finish completes the screen of a step with its text.
func (a *App) finish(text textchan.Text) {
	a.mu.Lock()
	defer a.mu.Unlock()
	s := &a.now
	s.Text, s.End, s.Part, s.More = text.Body, text.End, text.Part, text.More
	s.Encoding, s.Characters = render.Measure(text.Body)
	s.Allowed = a.budget.Chars[s.Encoding]
	s.Traces, s.Problems = a.traces, slices.Compact(a.problems)
	if s.End {
		s.Back, s.Home = "", ""
	} else if s.Part > 0 {
		s.Back = a.keys["back"]
	}
}

// HandleDelivery ignores reports: the simulator sends no messages.
func (*App) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

// Screen is the answer to the last event.
func (a *App) Screen() Screen {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.now
}

// Secret reports whether the last screen asks for a secret.
func (a *App) Secret() bool { return a.Screen().Secret() }

// Problems are the codes of what went wrong in the last step.
func (a *App) Problems() []string { return a.Screen().Problems }

func (a *App) problem(code string) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if !slices.Contains(a.problems, code) {
		a.problems = append(a.problems, code)
	}
}

func (a *App) trace(t textrt.RunTrace) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.traces = append(a.traces, t)
}

// saw notes the screen a run shows. The engine asks for it before the reply
// and after it, so that the last one counts.
func (a *App) saw(c *textrt.Conversation, s screen.Screen) {
	now := Screen{Place: c.Place(), LeftOut: c.LeftOut()}
	if s.Prompt != nil {
		now.Prompt = s.Prompt.Kind
	}
	if s.CanBack {
		now.Back = a.keys["back"]
	}
	if s.CanHome {
		now.Home = a.keys["home"]
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	a.now = now
}

func (a *App) options(h textrt.Host) textrt.ConversationOptions {
	return textrt.ConversationOptions{Host: h, Channel: registry.ChannelUSSD, Log: slog.New(codes(a.problem)), Tracer: a.trace}
}

// executor runs the one release of an app: no rollout, no kill switch and no
// experiment applies to a preview.
type executor struct{ a *App }

// Start opens the home menu, or what the digits after the short code choose
// from it.
func (x executor) Start(ctx context.Context, _, _ string, o textchan.StartOptions, h textrt.Host) (textchan.Run, error) {
	x.a.mu.Lock()
	rest := x.a.rest
	x.a.mu.Unlock()
	c, err := textrt.StartConversation(ctx, x.a.release, x.a.options(h), textrt.Entry{Locale: o.Locale, Rest: rest})
	if err != nil {
		return nil, fmt.Errorf("simulator: start the session: %w", err)
	}
	return run{Conversation: c, a: x.a}, nil
}

// Resume goes on from the snapshot, as a real instance does (CHN-012): what
// does not survive one is missing here as well.
func (x executor) Resume(ctx context.Context, _, _ string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	c, err := textrt.ResumeConversation(ctx, x.a.release, x.a.options(h), snapshot)
	if err != nil {
		return nil, fmt.Errorf("simulator: go on with the session: %w", err)
	}
	return run{Conversation: c, a: x.a}, nil
}

// run is a conversation as the engine sees it.
type run struct {
	*textrt.Conversation
	a *App
}

// Settings are the app's choices for its sessions.
func (r run) Settings() textchan.Settings { return textchan.Settings{FinishBySMS: r.FinishBySMS()} }

// Screen is what the person sees now.
func (r run) Screen() screen.Screen {
	s := r.Conversation.Screen()
	r.a.saw(r.Conversation, s)
	return s
}

// Reply applies the person's answer.
func (r run) Reply(ctx context.Context, answer screen.Reply) error {
	if err := r.Conversation.Reply(ctx, answer); err != nil {
		return fmt.Errorf("simulator: answer the screen: %w", err)
	}
	return nil
}

// hosts gives every step the same world.
type hosts struct{ w *world }

// Host returns the world.
func (h hosts) Host(context.Context, textchan.Scope) (textrt.Host, error) { return h.w, nil }

// nowhere takes the results that a real session sends by SMS.
type nowhere struct{}

// Send drops the result.
func (nowhere) Send(context.Context, textchan.Result) error { return nil }

// sessionKey seals the state of one app's sessions in memory.
type sessionKey []byte

// SessionKey returns the key.
func (k sessionKey) SessionKey(context.Context, string, string) ([]byte, string, error) {
	return k, "simulated", nil
}

// OpenKey returns the key.
func (k sessionKey) OpenKey(context.Context, string, string, string) ([]byte, error) { return k, nil }

// codes is a log that keeps the codes of the problems it is told, which hold
// nothing of what was typed.
type codes func(code string)

// Enabled takes everything.
func (codes) Enabled(context.Context, slog.Level) bool { return true }

// Handle keeps the code of a record.
func (h codes) Handle(_ context.Context, r slog.Record) error {
	r.Attrs(func(at slog.Attr) bool {
		if at.Key != "code" {
			return true
		}
		h(at.Value.String())
		return false
	})
	return nil
}

// WithAttrs has nothing to add.
func (h codes) WithAttrs([]slog.Attr) slog.Handler { return h }

// WithGroup has nothing to add.
func (h codes) WithGroup(string) slog.Handler { return h }
