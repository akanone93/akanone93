// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// Messaging serves MessagingService: the SMS an app sends (CHN-027, USSD-030,
// ADR-0130).
type Messaging struct{ h *Handlers }

var _ pluxv1connect.MessagingServiceHandler = Messaging{}

// MessagingAPI returns the MessagingService handler.
func (h *Handlers) MessagingAPI() Messaging { return Messaging{h: h} }

// SendSms sends a template for the device that calls. The app and the
// environment are the device's own.
func (s Messaging) SendSms(ctx context.Context, req *connect.Request[pluxv1.SendSmsRequest]) (*connect.Response[pluxv1.SendSmsResponse], error) {
	d, err := deviceOf(ctx)
	if err != nil {
		return nil, err
	}
	m := req.Msg
	id, err := s.h.Messaging.SendFromDevice(ctx, messaging.DeviceMessage{
		Device: messaging.Device{ID: d.DeviceID, Scope: messaging.Scope{Organization: d.OrganizationID, App: d.AppID, Environment: d.EnvironmentID}},
		Plugin: m.GetPlugin(), Version: m.GetPluginVersion(), Template: m.GetTemplate(), Params: m.GetParamsJson(), To: m.GetTo(),
		Locale: m.GetLocale(), IdempotencyKey: m.GetIdempotencyKey(), UserToken: m.GetUserToken(),
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&pluxv1.SendSmsResponse{MessageId: id}), nil
}

// GetSmsSettings returns how an app sends messages in an environment.
func (s Messaging) GetSmsSettings(ctx context.Context, req *connect.Request[pluxv1.GetSmsSettingsRequest]) (*connect.Response[pluxv1.GetSmsSettingsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetSmsSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		out, err := s.h.Messaging.GetSettings(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironmentId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetSmsSettingsResponse{Settings: smsSettingsProto(out)}, nil
	})
}

// UpdateSmsSettings replaces the settings.
func (s Messaging) UpdateSmsSettings(ctx context.Context, req *connect.Request[pluxv1.UpdateSmsSettingsRequest]) (*connect.Response[pluxv1.UpdateSmsSettingsResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.UpdateSmsSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := req.Msg.GetSettings()
		out, err := s.h.Messaging.UpdateSettings(ctx, p, messaging.Settings{
			App: in.GetAppId(), Environment: in.GetEnvironmentId(), Adapter: in.GetAdapterId(), Sender: in.GetSender(),
			DisabledTemplates: in.GetDisabledTemplates(), FromDevices: in.GetFromDevices(), Version: in.GetVersion(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.UpdateSmsSettingsResponse{Settings: smsSettingsProto(out)}, nil
	})
}

// ListSmsTemplates lists the templates of the live release.
func (s Messaging) ListSmsTemplates(ctx context.Context, req *connect.Request[pluxv1.ListSmsTemplatesRequest]) (*connect.Response[pluxv1.ListSmsTemplatesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListSmsTemplatesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		list, err := s.h.Messaging.ListTemplates(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironmentId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListSmsTemplatesResponse{}
		for _, t := range list {
			out.Templates = append(out.Templates, &pluxv1.SmsTemplateInfo{
				Plugin: t.Plugin, Template: t.Key, Description: t.Description, Texts: t.Texts, Params: t.Params, Enabled: t.Enabled,
			})
		}
		return out, nil
	})
}

// ListSmsMessages lists what became of the messages of an environment, the
// newest first.
func (s Messaging) ListSmsMessages(ctx context.Context, req *connect.Request[pluxv1.ListSmsMessagesRequest]) (*connect.Response[pluxv1.ListSmsMessagesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListSmsMessagesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "created_at desc", Filters: map[string]func(Item) string{
			"plugin":   func(m Item) string { return m.(*pluxv1.SmsMessage).GetPlugin() },
			"template": func(m Item) string { return m.(*pluxv1.SmsMessage).GetTemplate() },
			"channel":  func(m Item) string { return m.(*pluxv1.SmsMessage).GetChannel() },
		}}
		page := req.Msg.GetPage()
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		app, environment := req.Msg.GetAppId(), req.Msg.GetEnvironmentId()
		scope := app + "/" + environment
		before, size, err := s.h.Pages.Request(req.Spec().Procedure, scope, page)
		if err != nil {
			return nil, err
		}
		list, err := s.h.Messaging.List(ctx, p, app, environment, before, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListSmsMessagesResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, m := range list {
			last = storage.Cursor{ID: m.ID}
			if item := smsMessageProto(m); q.Keep(clauses, item) {
				out.Messages = append(out.Messages, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, scope, page, len(list), size, last)
		return out, Mask(page.GetReadMask(), out.Messages)
	})
}

func smsSettingsProto(s messaging.Settings) *pluxv1.SmsSettings {
	return &pluxv1.SmsSettings{
		AppId: s.App, EnvironmentId: s.Environment, AdapterId: s.Adapter, Sender: s.Sender, DisabledTemplates: s.DisabledTemplates,
		FromDevices: s.FromDevices, Version: s.Version, UpdatedAt: ts(s.UpdatedAt),
	}
}

func smsMessageProto(m messaging.Record) *pluxv1.SmsMessage {
	return &pluxv1.SmsMessage{
		Id: m.ID, Plugin: m.Plugin, Template: m.Template, Channel: m.Channel, State: smsStateProto(m.State), Reason: m.Reason,
		Segments: m.Segments, CreatedAt: ts(m.CreatedAt), UpdatedAt: ts(m.UpdatedAt),
	}
}

// smsStateProto converts a state. A message that is being sent still waits
// for the operator's answer.
func smsStateProto(state string) pluxv1.SmsState {
	switch state {
	case messaging.StateQueued, messaging.StateSending:
		return pluxv1.SmsState_SMS_STATE_QUEUED
	case messaging.StateSent:
		return pluxv1.SmsState_SMS_STATE_SENT
	case messaging.StateDelivered:
		return pluxv1.SmsState_SMS_STATE_DELIVERED
	case messaging.StateFailed:
		return pluxv1.SmsState_SMS_STATE_FAILED
	case messaging.StateExpired:
		return pluxv1.SmsState_SMS_STATE_EXPIRED
	default:
		return pluxv1.SmsState_SMS_STATE_UNSPECIFIED
	}
}
