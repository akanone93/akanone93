// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// UssdIdentity serves UssdIdentityService: the delegates and keys of an
// institution, and the exceptions of an app (USSD-020, USSD-026, ADR-0126,
// ADR-0127).
type UssdIdentity struct{ h *Handlers }

var _ pluxv1connect.UssdIdentityServiceHandler = UssdIdentity{}

// UssdIdentity returns the UssdIdentityService handler.
func (h *Handlers) UssdIdentity() UssdIdentity { return UssdIdentity{h: h} }

// inEnvironment is what every request of the service says about its place.
type inEnvironment interface {
	GetAppId() string
	GetEnvironment() string
}

// target is the app and the environment of a request.
func target(m inEnvironment) registry.AppTarget {
	return registry.AppTarget{App: m.GetAppId(), Environment: m.GetEnvironment()}
}

// GetUssdDelegate returns the delegate of an app for a purpose.
func (s UssdIdentity) GetUssdDelegate(ctx context.Context, req *connect.Request[pluxv1.GetUssdDelegateRequest]) (*connect.Response[pluxv1.GetUssdDelegateResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetUssdDelegateResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		d, err := s.h.Identities.GetDelegate(ctx, p, target(req.Msg), registry.Purpose(req.Msg.GetPurpose()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetUssdDelegateResponse{Delegate: ussdDelegateProto(d)}, nil
	})
}

// PutUssdDelegate configures the delegate of an app for a purpose.
func (s UssdIdentity) PutUssdDelegate(ctx context.Context, req *connect.Request[pluxv1.PutUssdDelegateRequest]) (*connect.Response[pluxv1.PutUssdDelegateResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.PutUssdDelegateResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		d, err := s.h.Identities.PutDelegate(ctx, p, target(req.Msg), registry.Purpose(req.Msg.GetPurpose()), registry.DelegateSettings{
			Transport: registry.Transport(req.Msg.GetTransport()), Endpoint: req.Msg.GetEndpoint(), Function: req.Msg.GetFunction(),
			ServerRoots: req.Msg.GetServerRoots(), ClientCertificate: req.Msg.GetClientCertificate(), ClientKey: req.Msg.GetClientKey(),
			Region: req.Msg.GetRegion(), AllowPrivate: req.Msg.GetAllowPrivateAddresses(), Enabled: req.Msg.GetEnabled(),
		}, req.Msg.GetExpectedVersion())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.PutUssdDelegateResponse{Delegate: ussdDelegateProto(d)}, nil
	})
}

// DeleteUssdDelegate removes the delegate and its keys.
func (s UssdIdentity) DeleteUssdDelegate(ctx context.Context, req *connect.Request[pluxv1.DeleteUssdDelegateRequest]) (*connect.Response[pluxv1.DeleteUssdDelegateResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.DeleteUssdDelegateResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		if err := s.h.Identities.DeleteDelegate(ctx, p, target(req.Msg), registry.Purpose(req.Msg.GetPurpose()), req.Msg.GetExpectedVersion()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.DeleteUssdDelegateResponse{}, nil
	})
}

// TestUssdDelegate calls the auth delegate without a real PIN. A delegate
// that fails is an answer and not an error: nothing is wrong with the
// request.
func (s UssdIdentity) TestUssdDelegate(ctx context.Context, req *connect.Request[pluxv1.TestUssdDelegateRequest]) (*connect.Response[pluxv1.TestUssdDelegateResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.TestUssdDelegateResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		r, err := s.h.Identities.TestDelegate(ctx, p, target(req.Msg), req.Msg.GetMsisdn())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.TestUssdDelegateResponse{Ok: r.OK}
		for _, x := range r.Steps {
			out.Steps = append(out.Steps, &pluxv1.UssdDelegateTestStep{Name: x.Name, Ok: x.OK, Problem: x.Problem})
		}
		return out, nil
	})
}

// AddInstitutionKey registers a public key of the institution.
func (s UssdIdentity) AddInstitutionKey(ctx context.Context, req *connect.Request[pluxv1.AddInstitutionKeyRequest]) (*connect.Response[pluxv1.AddInstitutionKeyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.AddInstitutionKeyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := registry.NewKey{Use: registry.KeyUse(req.Msg.GetUse()), KeyID: req.Msg.GetKeyId(), PublicKey: req.Msg.GetPublicKey()}
		if t := req.Msg.GetNotBefore(); t != nil {
			in.NotBefore = t.AsTime()
		}
		d, err := s.h.Identities.AddKey(ctx, p, target(req.Msg), in)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.AddInstitutionKeyResponse{Delegate: ussdDelegateProto(d)}, nil
	})
}

// RetireInstitutionKey ends the use of a key.
func (s UssdIdentity) RetireInstitutionKey(ctx context.Context, req *connect.Request[pluxv1.RetireInstitutionKeyRequest]) (*connect.Response[pluxv1.RetireInstitutionKeyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RetireInstitutionKeyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		var end time.Time
		if t := req.Msg.GetRetireAt(); t != nil {
			end = t.AsTime()
		}
		d, err := s.h.Identities.RetireKey(ctx, p, target(req.Msg), req.Msg.GetInstitutionKeyId(), end)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RetireInstitutionKeyResponse{Delegate: ussdDelegateProto(d)}, nil
	})
}

// RequestUssdException asks for an exception to the security profile.
func (s UssdIdentity) RequestUssdException(ctx context.Context, req *connect.Request[pluxv1.RequestUssdExceptionRequest]) (*connect.Response[pluxv1.RequestUssdExceptionResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RequestUssdExceptionResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		in := registry.ExceptionRequest{
			App: target(req.Msg), Channel: registry.Channel(req.Msg.GetChannel()), Guards: req.Msg.GetGuards(),
			AcceptUnknownSIMSwap: req.Msg.GetAcceptUnknownSimSwap(), Reason: req.Msg.GetReason(), ExpiresAt: req.Msg.GetExpiresAt().AsTime(),
		}
		for _, f := range req.Msg.GetFactors() {
			in.Factors = append(in.Factors, registry.Factor(f))
		}
		e, err := s.h.Identities.RequestException(ctx, p, in)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RequestUssdExceptionResponse{Exception: ussdExceptionProto(e)}, nil
	})
}

// ListUssdExceptions lists the exceptions of an app.
func (s UssdIdentity) ListUssdExceptions(ctx context.Context, req *connect.Request[pluxv1.ListUssdExceptionsRequest]) (*connect.Response[pluxv1.ListUssdExceptionsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListUssdExceptionsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "requested_at", Filters: map[string]func(Item) string{
			"state": func(m Item) string { return m.(*pluxv1.UssdException).GetState() },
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
		list, err := s.h.Identities.ListExceptions(ctx, p, target(req.Msg), after, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListUssdExceptionsResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, e := range list {
			last = storage.Cursor{ID: e.ID}
			if item := ussdExceptionProto(e); q.Keep(clauses, item) {
				out.Exceptions = append(out.Exceptions, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, p.OrganizationID, page, len(list), size, last)
		return out, Mask(page.GetReadMask(), out.Exceptions)
	})
}

// RevokeUssdException ends an exception.
func (s UssdIdentity) RevokeUssdException(ctx context.Context, req *connect.Request[pluxv1.RevokeUssdExceptionRequest]) (*connect.Response[pluxv1.RevokeUssdExceptionResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RevokeUssdExceptionResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Identities.RevokeException(ctx, p, target(req.Msg), req.Msg.GetExceptionId(), req.Msg.GetReason())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RevokeUssdExceptionResponse{Exception: ussdExceptionProto(e)}, nil
	})
}

// ussdDelegateProto converts a delegate.
func ussdDelegateProto(d registry.Delegate) *pluxv1.UssdDelegate {
	out := &pluxv1.UssdDelegate{
		Id: d.ID, AppId: d.App.App, Environment: d.App.Environment, Purpose: string(d.Purpose), Transport: string(d.Transport),
		Endpoint: d.Endpoint, Function: d.Function, ServerRoots: d.ServerRoots, ClientCertificate: d.ClientCertificate, ClientKeySet: d.ClientKeySet,
		Region: d.Region, OutsideResidencyRegion: d.OutsideResidencyRegion, Enabled: d.Enabled, Version: d.Version,
		AllowPrivateAddresses: d.AllowPrivate,
		CreatedAt:             ts(d.CreatedAt), UpdatedAt: ts(d.UpdatedAt),
	}
	for _, k := range d.Keys {
		out.Keys = append(out.Keys, &pluxv1.InstitutionKey{
			Id: k.ID, Use: string(k.Use), KeyId: k.KeyID, PublicKey: k.PublicKey, NotBefore: ts(k.NotBefore), RetiredAt: ts(k.RetiredAt), CreatedAt: ts(k.CreatedAt),
		})
	}
	return out
}

// ussdExceptionProto converts an exception.
func ussdExceptionProto(e registry.Exception) *pluxv1.UssdException {
	out := &pluxv1.UssdException{
		Id: e.ID, AppId: e.App.App, Environment: e.App.Environment, Channel: string(e.Channel), Guards: e.Guards,
		AcceptUnknownSimSwap: e.AcceptUnknownSIMSwap, Reason: e.Reason, ExpiresAt: ts(e.ExpiresAt), State: string(e.State),
		ApprovalRequestId: e.ApprovalRequest, RequestedBy: e.RequestedBy, RequestedAt: ts(e.RequestedAt),
		ApprovedBy: e.ApprovedBy, ApprovedAt: ts(e.ApprovedAt), EndedBy: e.EndedBy, EndedReason: e.EndedReason, EndedAt: ts(e.EndedAt), Version: e.Version,
	}
	for _, f := range e.Factors {
		out.Factors = append(out.Factors, string(f))
	}
	return out
}
