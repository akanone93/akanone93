// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textchantest is the suite every text channel and every executor
// passes with the session engine (CHN-028), with the fakes it needs: a
// scripted bank app, keys, hosts and a sender that remembers. It belongs to
// tests only.
package textchantest

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// The pages of the scripted app.
const (
	PageMenu   = "menu"
	PageTerms  = "terms"
	PageAmount = "amount"
	PagePIN    = "pin"
	PageSent   = "sent"
)

// App is an executor whose app is a small bank: a menu with the terms, which
// are longer than a screen, and a transfer that asks for an amount and a
// PIN. From the amount on a session has something unfinished. Its fields are
// set before it is used.
type App struct {
	// Before runs before a run starts, with an empty page, and before a page
	// takes a reply. It can fail, block and panic.
	Before func(ctx context.Context, page string, r screen.Reply) error
	// FinishBySMS is the app's choice for slow calls.
	FinishBySMS bool
	// Padding makes the snapshot larger.
	Padding int

	mu      sync.Mutex
	release int64
	starts  int
	pages   []string
	kinds   []screen.ReplyKind
}

// Publish makes a release the current one.
func (a *App) Publish(release int64) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.release = release
}

// Starts is how many runs were started.
func (a *App) Starts() int {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.starts
}

// Replied is the pages that took a reply, in order, separated by spaces.
func (a *App) Replied() string {
	a.mu.Lock()
	defer a.mu.Unlock()
	return strings.Join(a.pages, " ")
}

// Kinds is the kinds of the replies, in order.
func (a *App) Kinds() []screen.ReplyKind {
	a.mu.Lock()
	defer a.mu.Unlock()
	return append([]screen.ReplyKind(nil), a.kinds...)
}

// Start opens the menu on the current release.
func (a *App) Start(ctx context.Context, _, _ string, o textchan.StartOptions, _ textrt.Host) (textchan.Run, error) {
	a.mu.Lock()
	a.starts++
	release := a.release
	a.mu.Unlock()
	if a.Before != nil {
		if err := a.Before(ctx, "", screen.Reply{}); err != nil {
			return nil, err
		}
	}
	return &run{app: a, state: state{Page: PageMenu, On: release, Locale: o.Locale, Padding: strings.Repeat("x", a.Padding)}}, nil
}

// Resume continues from a snapshot.
func (a *App) Resume(_ context.Context, _, _ string, snapshot []byte, _ textrt.Host) (textchan.Run, error) {
	r := &run{app: a}
	if err := json.Unmarshal(snapshot, &r.state); err != nil {
		return nil, fmt.Errorf("textchantest: read the snapshot: %w", err)
	}
	return r, nil
}

// state is what a snapshot holds.
type state struct {
	Page, Amount, Refused, Locale, Padding string
	On                                     int64
}

type run struct {
	app   *App
	state state
}

func (r *run) Release() int64 { return r.state.On }

func (r *run) Settings() textchan.Settings {
	return textchan.Settings{FinishBySMS: r.app.FinishBySMS}
}

func (r *run) Snapshot() ([]byte, error) {
	b, err := json.Marshal(r.state)
	if err != nil {
		return nil, fmt.Errorf("textchantest: write the snapshot: %w", err)
	}
	return b, nil
}

// Unfinished is what a person is told whose transfer of an amount stopped.
func Unfinished(amount string) string { return "Your transfer of " + amount + " was not finished." }

func (r *run) Interrupted() string {
	if r.state.Page == PagePIN {
		return Unfinished(r.state.Amount)
	}
	return ""
}

func (r *run) Screen() screen.Screen {
	s := screen.Screen{Title: fmt.Sprintf("Bank %d", r.state.On), Error: r.state.Refused, Locale: r.state.Locale}
	switch r.state.Page {
	case PageMenu:
		s.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Choices: []screen.Choice{{Label: "Terms"}, {Label: "Transfer"}}}
	case PageTerms:
		for i := range 12 {
			s.Body = append(s.Body, screen.Block{Text: fmt.Sprintf("Term %d", i+1)})
		}
		s.CanBack = true
	case PageAmount:
		s.Prompt = &screen.Prompt{Kind: screen.PromptInput, Label: "Amount", Input: "number"}
	case PagePIN:
		s.Prompt = &screen.Prompt{Kind: screen.PromptSecret, Label: "PIN"}
	case PageSent:
		s.Body, s.End = []screen.Block{{Text: "Sent " + r.state.Amount}}, true
	}
	return s
}

func (r *run) Reply(ctx context.Context, reply screen.Reply) error {
	page := r.state.Page
	r.app.mu.Lock()
	r.app.pages, r.app.kinds = append(r.app.pages, page), append(r.app.kinds, reply.Kind)
	r.app.mu.Unlock()
	if r.app.Before != nil {
		if err := r.app.Before(ctx, page, reply); err != nil {
			return err
		}
	}
	r.state.Refused = ""
	switch page {
	case PageMenu:
		r.state.Page = []string{PageTerms, PageAmount}[reply.Index]
	case PageTerms:
		r.state.Page = PageMenu
	case PageAmount:
		if strings.Trim(reply.Text, "0123456789") != "" {
			r.state.Refused = "Only digits"
			return nil
		}
		r.state.Page, r.state.Amount = PagePIN, reply.Text
	case PagePIN:
		r.state.Page = PageSent
	}
	return nil
}
