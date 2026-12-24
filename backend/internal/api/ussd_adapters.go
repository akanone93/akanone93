// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
)

// UssdAdapters serves UssdAdapterService: the connections to operators and
// providers (USSD-002, USSD-010, ADR-0129).
type UssdAdapters struct{ h *Handlers }

var _ pluxv1connect.UssdAdapterServiceHandler = UssdAdapters{}

// UssdAdapters returns the UssdAdapterService handler.
func (h *Handlers) UssdAdapters() UssdAdapters { return UssdAdapters{h: h} }

// ListGatewayProfiles lists the operator profiles of the installation.
func (s UssdAdapters) ListGatewayProfiles(ctx context.Context, req *connect.Request[pluxv1.ListGatewayProfilesRequest]) (*connect.Response[pluxv1.ListGatewayProfilesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListGatewayProfilesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		profiles, err := s.h.Connections.Profiles(p)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListGatewayProfilesResponse{}
		for _, x := range profiles {
			out.Profiles = append(out.Profiles, gatewayProfileProto(x))
		}
		return out, nil
	})
}

// CreateUssdAdapter configures a connection from a profile.
func (s UssdAdapters) CreateUssdAdapter(ctx context.Context, req *connect.Request[pluxv1.CreateUssdAdapterRequest]) (*connect.Response[pluxv1.CreateUssdAdapterResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.CreateUssdAdapterResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), req.Msg.GetOrgId())
		if err != nil {
			return nil, err
		}
		c, err := s.h.Connections.Create(ctx, p, req.Msg.GetProfile(), connections.Settings{
			Name: req.Msg.GetName(), Values: req.Msg.GetValues(), Secrets: req.Msg.GetSecrets(),
			Networks: req.Msg.GetAllowedNetworks(), Region: req.Msg.GetRegion(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.CreateUssdAdapterResponse{Adapter: ussdAdapterProto(c.Adapter), CallbackPath: c.CallbackPath}, nil
	})
}

// UpdateUssdAdapter changes a connection. An update that waits for an
// approval is an answer and not an error, as in SwitchShortCodeAdapter.
func (s UssdAdapters) UpdateUssdAdapter(ctx context.Context, req *connect.Request[pluxv1.UpdateUssdAdapterRequest]) (*connect.Response[pluxv1.UpdateUssdAdapterResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.UpdateUssdAdapterResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		u, err := s.h.Connections.Update(ctx, p, req.Msg.GetId(), connections.Settings{
			Name: req.Msg.GetName(), Values: req.Msg.GetValues(), Secrets: req.Msg.GetSecrets(),
			Networks: req.Msg.GetAllowedNetworks(), Region: req.Msg.GetRegion(),
		}, req.Msg.GetEnabled(), req.Msg.GetExpectedVersion())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.UpdateUssdAdapterResponse{Adapter: ussdAdapterProto(u.Adapter), PendingApproval: u.PendingApproval}, nil
	})
}

// ListUssdAdapters lists the organisation's connections with their state.
func (s UssdAdapters) ListUssdAdapters(ctx context.Context, req *connect.Request[pluxv1.ListUssdAdaptersRequest]) (*connect.Response[pluxv1.ListUssdAdaptersResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListUssdAdaptersResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), req.Msg.GetOrgId())
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "created_at", Filters: map[string]func(Item) string{
			"profile": func(m Item) string { return m.(*pluxv1.UssdAdapter).GetProfile() },
		}}
		page := req.Msg.GetPage()
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		after, size, err := s.h.Pages.Request(req.Spec().Procedure, p.OrganizationID, page)
		if err != nil {
			return nil, err
		}
		list, err := s.h.Connections.List(ctx, p, after, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListUssdAdaptersResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, a := range list {
			last = storage.Cursor{ID: a.ID}
			if item := ussdAdapterProto(a); q.Keep(clauses, item) {
				out.Adapters = append(out.Adapters, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, p.OrganizationID, page, len(list), size, last)
		return out, Mask(page.GetReadMask(), out.Adapters)
	})
}

// DeleteUssdAdapter removes a connection that serves no short code.
func (s UssdAdapters) DeleteUssdAdapter(ctx context.Context, req *connect.Request[pluxv1.DeleteUssdAdapterRequest]) (*connect.Response[pluxv1.DeleteUssdAdapterResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.DeleteUssdAdapterResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		if err := s.h.Connections.Delete(ctx, p, req.Msg.GetId()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.DeleteUssdAdapterResponse{}, nil
	})
}

// SwitchShortCodeAdapter makes another connection the active one of a code.
// A change that waits for an approval is an answer and not an error: nothing
// is wrong with the request.
func (s UssdAdapters) SwitchShortCodeAdapter(ctx context.Context, req *connect.Request[pluxv1.SwitchShortCodeAdapterRequest]) (*connect.Response[pluxv1.SwitchShortCodeAdapterResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SwitchShortCodeAdapterResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		r, err := s.h.Connections.Switch(ctx, p, req.Msg.GetShortCodeId(), req.Msg.GetAdapterId(), req.Msg.GetReason())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SwitchShortCodeAdapterResponse{ShortCode: shortCodeProto(r.ShortCode), PendingApprovalId: r.PendingApproval}, nil
	})
}

// gatewayProfileProto converts a profile.
func gatewayProfileProto(p profile.Profile) *pluxv1.GatewayProfile {
	out := &pluxv1.GatewayProfile{
		Id: p.ID, Title: p.Title, Description: p.Description, Kind: p.Kind, Country: p.Country, Capabilities: p.Capabilities,
	}
	for _, f := range p.Fields {
		out.Fields = append(out.Fields, &pluxv1.GatewayProfileField{
			Name: f.Name, Label: f.Label, Description: f.Description, Type: f.Type, Required: f.Required, Default: f.Default,
		})
	}
	return out
}

// ussdAdapterProto converts a connection.
func ussdAdapterProto(a connections.Adapter) *pluxv1.UssdAdapter {
	out := &pluxv1.UssdAdapter{
		Id: a.ID, OrgId: a.OrganizationID, Name: a.Name, Profile: a.Profile, Values: a.Values, SecretsSet: a.SecretsSet,
		Region: a.Region, Enabled: a.Enabled, ShortCodeIds: a.ShortCodeIDs, Ready: a.Ready, Problem: a.Problem,
		OutsideResidencyRegion: a.OutsideResidencyRegion, Version: a.Version, CreatedAt: ts(a.CreatedAt), UpdatedAt: ts(a.UpdatedAt),
	}
	for _, n := range a.Networks {
		out.AllowedNetworks = append(out.AllowedNetworks, n.String())
	}
	return out
}
