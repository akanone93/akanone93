// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
	ussdpush "github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// UssdPush serves UssdPushService: the sessions an app starts from the
// network's side (USSD-029, ADR-0130).
type UssdPush struct{ h *Handlers }

var _ pluxv1connect.UssdPushServiceHandler = UssdPush{}

// UssdPush returns the UssdPushService handler.
func (h *Handlers) UssdPush() UssdPush { return UssdPush{h: h} }

// GetUssdPushSettings returns what an app may push in an environment.
func (s UssdPush) GetUssdPushSettings(ctx context.Context, req *connect.Request[pluxv1.GetUssdPushSettingsRequest]) (*connect.Response[pluxv1.GetUssdPushSettingsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetUssdPushSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		out, err := s.h.UssdPushes.GetSettings(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironment())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetUssdPushSettingsResponse{Settings: ussdPushSettingsProto(out)}, nil
	})
}

// SetUssdPushSettings replaces the settings, or says which approval the
// change waits for.
func (s UssdPush) SetUssdPushSettings(ctx context.Context, req *connect.Request[pluxv1.SetUssdPushSettingsRequest]) (*connect.Response[pluxv1.SetUssdPushSettingsResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetUssdPushSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := req.Msg.GetSettings()
		quiet := in.GetQuietHours()
		out, err := s.h.UssdPushes.SetSettings(ctx, p, ussdpush.Settings{
			App: in.GetAppId(), Environment: in.GetEnvironment(),
			Confirmation: in.GetConfirmation(), ServerPrompt: in.GetServerPrompt(), PINInPush: in.GetPinInPush(),
			RegisteredName: in.GetRegisteredName(),
			QuietHours:     ussdpush.QuietHours{Start: quiet.GetStart(), End: quiet.GetEnd(), TimeZone: quiet.GetTimeZone()},
			Version:        req.Msg.GetExpectedVersion(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetUssdPushSettingsResponse{Settings: ussdPushSettingsProto(out.Settings), PendingApproval: out.PendingApproval}, nil
	})
}

// SendUssdPrompt queues a push for a server of the app.
func (s UssdPush) SendUssdPrompt(ctx context.Context, req *connect.Request[pluxv1.SendUssdPromptRequest]) (*connect.Response[pluxv1.SendUssdPromptResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SendUssdPromptResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		id, err := s.h.UssdPushes.Prompt(ctx, p, ussdpush.Prompt{
			App: m.GetAppId(), Environment: m.GetEnvironment(), Use: ussdPushUse(m.GetUse()), To: m.GetNumber(), EndUser: m.GetEndUserId(),
			Plugin: m.GetPlugin(), Page: m.GetPage(), Params: m.GetParams(), PIN: m.GetAsksPin(), IdempotencyKey: m.GetIdempotencyKey(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SendUssdPromptResponse{PushId: id}, nil
	})
}

// ListUssdPushes lists what became of the pushes of an environment, the
// newest first.
func (s UssdPush) ListUssdPushes(ctx context.Context, req *connect.Request[pluxv1.ListUssdPushesRequest]) (*connect.Response[pluxv1.ListUssdPushesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListUssdPushesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "created_at desc", Filters: map[string]func(Item) string{
			"plugin": func(m Item) string { return m.(*pluxv1.UssdPush).GetPlugin() },
			"page":   func(m Item) string { return m.(*pluxv1.UssdPush).GetPage() },
			"reason": func(m Item) string { return m.(*pluxv1.UssdPush).GetReason() },
		}}
		page := req.Msg.GetPage()
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		app, environment := req.Msg.GetAppId(), req.Msg.GetEnvironment()
		scope := app + "/" + environment
		before, size, err := s.h.Pages.Request(req.Spec().Procedure, scope, page)
		if err != nil {
			return nil, err
		}
		list, err := s.h.UssdPushes.List(ctx, p, app, environment, before, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListUssdPushesResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, r := range list {
			last = storage.Cursor{ID: r.ID}
			if item := ussdPushProto(r); q.Keep(clauses, item) {
				out.Pushes = append(out.Pushes, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, scope, page, len(list), size, last)
		return out, Mask(page.GetReadMask(), out.Pushes)
	})
}

func ussdPushSettingsProto(s ussdpush.Settings) *pluxv1.UssdPushSettings {
	return &pluxv1.UssdPushSettings{
		AppId: s.App, Environment: s.Environment, Confirmation: s.Confirmation, ServerPrompt: s.ServerPrompt, PinInPush: s.PINInPush,
		RegisteredName: s.RegisteredName,
		QuietHours:     &pluxv1.UssdQuietHours{Start: s.QuietHours.Start, End: s.QuietHours.End, TimeZone: s.QuietHours.TimeZone},
		Version:        s.Version, UpdatedAt: ts(s.UpdatedAt),
	}
}

func ussdPushProto(r ussdpush.Record) *pluxv1.UssdPush {
	out := &pluxv1.UssdPush{
		Id: r.ID, Plugin: r.Plugin, Page: r.Page, AsksPin: r.PIN, State: ussdPushStateProto(r.State), Reason: r.Reason,
		CreatedAt: ts(r.CreatedAt), UpdatedAt: ts(r.UpdatedAt),
	}
	switch r.Use {
	case ussdpush.UseConfirmation:
		out.Use = pluxv1.UssdPushUse_USSD_PUSH_USE_CONFIRMATION
	case ussdpush.UseServerPrompt:
		out.Use = pluxv1.UssdPushUse_USSD_PUSH_USE_SERVER_PROMPT
	}
	return out
}

// ussdPushUse converts the use a caller names. The service refuses one that
// this version does not know.
func ussdPushUse(use pluxv1.UssdPushUse) ussdpush.Use {
	switch use {
	case pluxv1.UssdPushUse_USSD_PUSH_USE_UNSPECIFIED, pluxv1.UssdPushUse_USSD_PUSH_USE_SERVER_PROMPT:
		return ussdpush.UseServerPrompt
	case pluxv1.UssdPushUse_USSD_PUSH_USE_CONFIRMATION:
		return ussdpush.UseConfirmation
	default:
		return ussdpush.Use(use.String())
	}
}

// ussdPushStateProto converts a state. A push that is being sent still waits
// for the operator's answer.
func ussdPushStateProto(state string) pluxv1.UssdPushState {
	switch state {
	case ussdpush.StateQueued, ussdpush.StateSending:
		return pluxv1.UssdPushState_USSD_PUSH_STATE_QUEUED
	case ussdpush.StateSent:
		return pluxv1.UssdPushState_USSD_PUSH_STATE_SENT
	case ussdpush.StateFailed:
		return pluxv1.UssdPushState_USSD_PUSH_STATE_FAILED
	case ussdpush.StateExpired:
		return pluxv1.UssdPushState_USSD_PUSH_STATE_EXPIRED
	default:
		return pluxv1.UssdPushState_USSD_PUSH_STATE_UNSPECIFIED
	}
}
