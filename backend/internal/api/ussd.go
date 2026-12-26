// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"net/http"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// Ussd serves UssdService: the short codes of an organisation, what they open
// and an app's settings on the channel (USSD-012 to USSD-014, CHN-024,
// ADR-0131).
type Ussd struct{ h *Handlers }

var _ pluxv1connect.UssdServiceHandler = Ussd{}

// Ussd returns the UssdService handler.
func (h *Handlers) Ussd() Ussd { return Ussd{h: h} }

// RegisterShortCode records a short code of the organisation.
func (s Ussd) RegisterShortCode(ctx context.Context, req *connect.Request[pluxv1.RegisterShortCodeRequest]) (*connect.Response[pluxv1.RegisterShortCodeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RegisterShortCodeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), req.Msg.GetOrgId())
		if err != nil {
			return nil, err
		}
		c, err := s.h.ShortCodes.Register(ctx, p, req.Msg.GetCode(), req.Msg.GetCountry(), req.Msg.GetDescription())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RegisterShortCodeResponse{ShortCode: shortCodeProto(c)}, nil
	})
}

// ListShortCodes lists the short codes of the organisation, or, for an
// installation administrator who names none, those of every organisation that
// wait for a decision.
func (s Ussd) ListShortCodes(ctx context.Context, req *connect.Request[pluxv1.ListShortCodesRequest]) (*connect.Response[pluxv1.ListShortCodesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListShortCodesResponse, error) {
		scope, list, err := s.shortCodes(ctx, req.Header(), req.Msg.GetOrgId())
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "created_at", Filters: map[string]func(Item) string{
			"country": func(m Item) string { return m.(*pluxv1.ShortCode).GetCountry() },
			"state":   func(m Item) string { return m.(*pluxv1.ShortCode).GetState().String() },
		}}
		page := req.Msg.GetPage()
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		after, size, err := s.h.Pages.Request(req.Spec().Procedure, scope, page)
		if err != nil {
			return nil, err
		}
		codes, err := list(ctx, after, size)
		if err != nil {
			return nil, err
		}
		out := &pluxv1.ListShortCodesResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, c := range codes {
			last = storage.Cursor{ID: c.ID}
			if item := shortCodeProto(c); q.Keep(clauses, item) {
				out.ShortCodes = append(out.ShortCodes, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, scope, page, len(codes), size, last)
		return out, Mask(page.GetReadMask(), out.ShortCodes)
	})
}

// shortCodes returns the list a caller asks for, and what binds its page
// tokens to it.
func (s Ussd) shortCodes(ctx context.Context, header http.Header, org string) (string, func(context.Context, storage.Cursor, int32) ([]routing.ShortCode, error), error) {
	id, err := identity(ctx)
	if err != nil {
		return "", nil, err
	}
	if org == "" && id.Kind == auth.KindUser && id.InstallationAdmin {
		return "installation", func(ctx context.Context, after storage.Cursor, size int32) ([]routing.ShortCode, error) {
			return s.h.ShortCodes.ListAwaiting(ctx, id, after, size) //nolint:wrapcheck // a domain error
		}, nil
	}
	p, err := s.h.principal(ctx, header, org)
	if err != nil {
		return "", nil, err
	}
	return p.OrganizationID, func(ctx context.Context, after storage.Cursor, size int32) ([]routing.ShortCode, error) {
		return s.h.ShortCodes.List(ctx, p, after, size) //nolint:wrapcheck // a domain error
	}, nil
}

// StartShortCodeProof returns the one-time number to dial.
func (s Ussd) StartShortCodeProof(ctx context.Context, req *connect.Request[pluxv1.StartShortCodeProofRequest]) (*connect.Response[pluxv1.StartShortCodeProofResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.StartShortCodeProofResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		c, err := s.h.ShortCodes.StartProof(ctx, p, req.Msg.GetShortCodeId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.StartShortCodeProofResponse{Dial: c.Dial, ExpiresAt: ts(c.ExpiresAt)}, nil
	})
}

// ConfirmShortCode records the operator's confirmation. The caller is an
// installation administrator, who need not belong to the organisation.
func (s Ussd) ConfirmShortCode(ctx context.Context, req *connect.Request[pluxv1.ConfirmShortCodeRequest]) (*connect.Response[pluxv1.ConfirmShortCodeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.ConfirmShortCodeResponse, error) {
		id, err := identity(ctx)
		if err != nil {
			return nil, err
		}
		c, err := s.h.ShortCodes.Confirm(ctx, id, req.Msg.GetShortCodeId(), req.Msg.GetReference())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.ConfirmShortCodeResponse{ShortCode: shortCodeProto(c)}, nil
	})
}

// DecideShortCode approves or refuses a proven short code, for an
// installation administrator.
func (s Ussd) DecideShortCode(ctx context.Context, req *connect.Request[pluxv1.DecideShortCodeRequest]) (*connect.Response[pluxv1.DecideShortCodeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.DecideShortCodeResponse, error) {
		id, err := identity(ctx)
		if err != nil {
			return nil, err
		}
		c, err := s.h.ShortCodes.Decide(ctx, id, req.Msg.GetShortCodeId(), req.Msg.GetApprove(), req.Msg.GetNote())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.DecideShortCodeResponse{ShortCode: shortCodeProto(c)}, nil
	})
}

// ReleaseShortCode gives a short code up.
func (s Ussd) ReleaseShortCode(ctx context.Context, req *connect.Request[pluxv1.ReleaseShortCodeRequest]) (*connect.Response[pluxv1.ReleaseShortCodeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.ReleaseShortCodeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		if err := s.h.ShortCodes.Release(ctx, p, req.Msg.GetShortCodeId()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.ReleaseShortCodeResponse{}, nil
	})
}

// GetShortCodeRoutes returns what a short code opens.
func (s Ussd) GetShortCodeRoutes(ctx context.Context, req *connect.Request[pluxv1.GetShortCodeRoutesRequest]) (*connect.Response[pluxv1.GetShortCodeRoutesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetShortCodeRoutesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		r, err := s.h.ShortCodes.GetRoutes(ctx, p, req.Msg.GetShortCodeId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetShortCodeRoutesResponse{Routes: routesProto(r)}, nil
	})
}

// SetShortCodeRoutes replaces what a short code opens. The version the
// request replaces is expected_version; the one inside routes is ignored.
func (s Ussd) SetShortCodeRoutes(ctx context.Context, req *connect.Request[pluxv1.SetShortCodeRoutesRequest]) (*connect.Response[pluxv1.SetShortCodeRoutesResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetShortCodeRoutesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := routesOf(req.Msg.GetRoutes())
		in.Version = req.Msg.GetExpectedVersion()
		r, err := s.h.ShortCodes.SetRoutes(ctx, p, in)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetShortCodeRoutesResponse{Routes: routesProto(r)}, nil
	})
}

// GetUssdSettings returns an app's settings on the channel.
func (s Ussd) GetUssdSettings(ctx context.Context, req *connect.Request[pluxv1.GetUssdSettingsRequest]) (*connect.Response[pluxv1.GetUssdSettingsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetUssdSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		v, err := s.h.ShortCodes.GetSettings(ctx, p, routing.AppTarget{App: req.Msg.GetAppId(), Environment: req.Msg.GetEnvironment()})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetUssdSettingsResponse{Settings: ussdSettingsProto(v)}, nil
	})
}

// SetUssdSettings replaces them. The version the request replaces is
// expected_version; the one inside settings is ignored.
func (s Ussd) SetUssdSettings(ctx context.Context, req *connect.Request[pluxv1.SetUssdSettingsRequest]) (*connect.Response[pluxv1.SetUssdSettingsResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetUssdSettingsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := req.Msg.GetSettings()
		v, err := s.h.ShortCodes.SetSettings(ctx, p, routing.AppSettings{
			App:     routing.AppTarget{App: in.GetAppId(), Environment: in.GetEnvironment()},
			Version: req.Msg.GetExpectedVersion(), Paused: in.GetPaused(), PausedMessage: in.GetPausedMessage(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetUssdSettingsResponse{Settings: ussdSettingsProto(v)}, nil
	})
}

// shortCodeState converts how far a code has come.
func shortCodeState(s routing.State) pluxv1.ShortCodeState {
	switch s {
	case routing.StateUnproven:
		return pluxv1.ShortCodeState_SHORT_CODE_STATE_UNPROVEN
	case routing.StateProven:
		return pluxv1.ShortCodeState_SHORT_CODE_STATE_PROVEN
	case routing.StateActive:
		return pluxv1.ShortCodeState_SHORT_CODE_STATE_ACTIVE
	case routing.StateRefused:
		return pluxv1.ShortCodeState_SHORT_CODE_STATE_REFUSED
	}
	return pluxv1.ShortCodeState_SHORT_CODE_STATE_UNSPECIFIED
}

// shortCodeProof converts how a code was proven.
func shortCodeProof(p routing.Proof) pluxv1.ShortCodeProof {
	switch p {
	case routing.ProofDial:
		return pluxv1.ShortCodeProof_SHORT_CODE_PROOF_DIAL
	case routing.ProofOperator:
		return pluxv1.ShortCodeProof_SHORT_CODE_PROOF_OPERATOR
	}
	return pluxv1.ShortCodeProof_SHORT_CODE_PROOF_UNSPECIFIED
}

// shortCodeProto converts a short code.
func shortCodeProto(c routing.ShortCode) *pluxv1.ShortCode {
	return &pluxv1.ShortCode{
		Id: c.ID, OrgId: c.OrganizationID, Code: c.Code, Country: c.Country, AdapterId: c.AdapterID,
		State: shortCodeState(c.State), Proof: shortCodeProof(c.Proof), Description: c.Description, DecisionNote: c.DecisionNote,
		CreatedAt: ts(c.CreatedAt), ProvenAt: optionalTime(c.ProvenAt), DecidedAt: optionalTime(c.DecidedAt),
	}
}

// optionalTime leaves out a time that has not come.
func optionalTime(t time.Time) *timestamppb.Timestamp {
	if t.IsZero() {
		return nil
	}
	return ts(t)
}

// routesProto converts the routes of a code.
func routesProto(r routing.Routes) *pluxv1.ShortCodeRoutes {
	out := &pluxv1.ShortCodeRoutes{ShortCodeId: r.ShortCodeID, Version: r.Version, MenuTitle: r.MenuTitle}
	if r.App != nil {
		out.App = appTargetProto(*r.App)
	}
	for _, m := range r.Menu {
		out.Menu = append(out.Menu, &pluxv1.UssdMenuEntry{App: appTargetProto(m.App), Label: m.Label, Hidden: m.Hidden})
	}
	for _, c := range r.SubCodes {
		out.SubCodes = append(out.SubCodes, &pluxv1.UssdSubCode{Code: c.Code, App: appTargetProto(c.App), Plugin: c.Plugin, Route: c.Route})
	}
	return out
}

// routesOf converts the routes of a request.
func routesOf(in *pluxv1.ShortCodeRoutes) routing.Routes {
	out := routing.Routes{ShortCodeID: in.GetShortCodeId(), MenuTitle: in.GetMenuTitle()}
	if in.GetApp() != nil {
		app := appTargetOf(in.GetApp())
		out.App = &app
	}
	for _, m := range in.GetMenu() {
		out.Menu = append(out.Menu, routing.MenuEntry{App: appTargetOf(m.GetApp()), Label: m.GetLabel(), Hidden: m.GetHidden()})
	}
	for _, c := range in.GetSubCodes() {
		out.SubCodes = append(out.SubCodes, routing.SubCode{Code: c.GetCode(), App: appTargetOf(c.GetApp()), Plugin: c.GetPlugin(), Route: c.GetRoute()})
	}
	return out
}

// appTargetProto converts an app in an environment.
func appTargetProto(t routing.AppTarget) *pluxv1.UssdAppTarget {
	return &pluxv1.UssdAppTarget{AppId: t.App, Environment: t.Environment}
}

// appTargetOf converts an app in an environment of a request.
func appTargetOf(t *pluxv1.UssdAppTarget) routing.AppTarget {
	return routing.AppTarget{App: t.GetAppId(), Environment: t.GetEnvironment()}
}

// ussdSettingsProto converts an app's settings.
func ussdSettingsProto(v routing.AppSettings) *pluxv1.UssdSettings {
	return &pluxv1.UssdSettings{
		AppId: v.App.App, Environment: v.App.Environment, Version: v.Version, Paused: v.Paused,
		PausedMessage: v.PausedMessage, UpdatedAt: optionalTime(v.UpdatedAt),
	}
}
