// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textrun is the executor of the text channels: it gives the session
// engine (package textchan) conversations with the releases that a server
// runtime serves (package ussd/release). It decides which release a session
// runs on and what is switched off at each step; the conversation itself is
// package textrt, which knows neither of the two (CHN-009, CHN-013).
package textrun

import (
	"context"
	"errors"
	"fmt"
	"log/slog"

	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
)

// Releases gives the releases of an app; release.Releases implements it.
type Releases interface {
	// For returns the release that serves a caller now.
	For(ctx context.Context, ref release.Ref, caller release.Caller) (*release.Serving, error)
	// Pinned returns the release a session began with, PLX-4502 when it may
	// not be used any more.
	Pinned(ctx context.Context, ref release.Ref, sequence int64) (*release.Serving, error)
}

// Traced is a host that takes the traces of runs (ACT-030).
type Traced interface{ Trace(t textrt.RunTrace) }

// Service is how an app is served on the text channel.
type Service struct {
	// Ref names the organization and the release channel of the app.
	release.Ref
	// Region is the country of the short code, for rollouts and targeting
	// rules; empty when it is not known.
	Region string
}

// Options is what an Executor needs.
type Options struct {
	Releases Releases
	// Service finds how an app of an environment is served: the engine names
	// the two only.
	Service func(ctx context.Context, app, environment string) (Service, error)
	// Channel is the key of the text channel in the registry, which tags the
	// telemetry (CHN-022); empty for USSD.
	Channel string
	// Log takes the codes of the problems sessions report; nil for no log.
	Log *slog.Logger
}

// Executor implements textchan.Executor. Any number of sessions use it at
// the same time, and it keeps none.
type Executor struct{ o Options }

var _ textchan.Executor = (*Executor)(nil)

// New returns an executor.
func New(o Options) (*Executor, error) {
	if o.Releases == nil || o.Service == nil {
		return nil, errors.New("textrun: an executor needs releases and how an app is served")
	}
	if o.Channel == "" {
		o.Channel = registry.ChannelUSSD
	}
	return &Executor{o: o}, nil
}

// Start opens a session on the release that serves the subject now
// (CHN-023).
func (x *Executor) Start(ctx context.Context, app, environment string, o textchan.StartOptions, h textrt.Host) (textchan.Run, error) {
	at, err := x.service(ctx, app, environment)
	if err != nil {
		return nil, err
	}
	caller := release.Caller{Locale: o.Locale, Region: at.Region}
	if o.Subject != "" {
		caller.UserHash = release.UserHash(o.Subject)
	}
	serving, err := x.o.Releases.For(ctx, at.Ref, caller)
	if err != nil {
		return nil, fmt.Errorf("textrun: find the release of a new session: %w", err)
	}
	c, err := textrt.StartConversation(ctx, serving.Release, x.options(at, serving, h), textrt.Entry{
		Plugin: o.Plugin, Page: o.Page, Params: o.Params, Rest: o.Rest, Locale: o.Locale, Subject: o.Subject, Identity: o.Identity,
	})
	if err != nil {
		return nil, fmt.Errorf("textrun: start a session: %w", err)
	}
	return run{c}, nil
}

// Resume goes on with a session on the release it began with (CHN-013), with
// what is switched off now (CHN-024).
func (x *Executor) Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	at, err := x.service(ctx, app, environment)
	if err != nil {
		return nil, err
	}
	sequence, err := textrt.PinnedRelease(snapshot)
	if err != nil {
		return nil, fmt.Errorf("textrun: read the release of a session: %w", err)
	}
	serving, err := x.o.Releases.Pinned(ctx, at.Ref, sequence)
	if err != nil {
		return nil, fmt.Errorf("textrun: find the release of a session: %w", err)
	}
	c, err := textrt.ResumeConversation(ctx, serving.Release, x.options(at, serving, h), snapshot)
	if err != nil {
		return nil, fmt.Errorf("textrun: resume a session: %w", err)
	}
	return run{c}, nil
}

func (x *Executor) service(ctx context.Context, app, environment string) (Service, error) {
	at, err := x.o.Service(ctx, app, environment)
	if err != nil {
		return Service{}, fmt.Errorf("textrun: find how the app is served: %w", err)
	}
	return at, nil
}

func (x *Executor) options(at Service, serving *release.Serving, h textrt.Host) textrt.ConversationOptions {
	facts := map[string]any{"channel": at.Channel}
	if at.Region != "" {
		facts["region"] = at.Region
	}
	control := serving.Control
	var tracer textrt.Tracer
	if x, ok := h.(Traced); ok {
		tracer = x.Trace
	}
	return textrt.ConversationOptions{
		Host: h, Tracer: tracer, Control: control, Channel: x.o.Channel, Log: x.o.Log,
		Rollouts: textrt.Rollouts{Flags: control.Flags(), Experiments: control.Experiments(), Holdout: control.Holdout(), Facts: facts},
	}
}

// run is a conversation as the engine sees it.
type run struct{ *textrt.Conversation }

// Settings are the app's choices for its sessions.
func (r run) Settings() textchan.Settings { return textchan.Settings{FinishBySMS: r.FinishBySMS()} }

// Reply applies the person's answer.
func (r run) Reply(ctx context.Context, answer screen.Reply) error {
	if err := r.Conversation.Reply(ctx, answer); err != nil {
		return fmt.Errorf("textrun: answer a screen: %w", err)
	}
	return nil
}
