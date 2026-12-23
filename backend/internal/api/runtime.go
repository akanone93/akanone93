// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"encoding/hex"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// ServerRuntime serves ServerRuntimeService: the server runtimes an
// installation administrator enrols (USSD-031, USSD-032, ADR-0125), and the
// text-channel keys they are given.
type ServerRuntime struct{ h *Handlers }

var _ pluxv1connect.ServerRuntimeServiceHandler = ServerRuntime{}

// ServerRuntime returns the ServerRuntimeService handler.
func (h *Handlers) ServerRuntime() ServerRuntime { return ServerRuntime{h: h} }

// EnrolServerRuntime lets a runtime serve the apps in its scopes.
func (s ServerRuntime) EnrolServerRuntime(ctx context.Context, req *connect.Request[pluxv1.EnrolServerRuntimeRequest]) (*connect.Response[pluxv1.EnrolServerRuntimeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.EnrolServerRuntimeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Runtimes.Enrol(ctx, p, runtimes.EnrolParams{
			Request: req.Msg.GetRequest(), Name: req.Msg.GetName(), WorkloadIdentity: req.Msg.GetWorkloadIdentity(),
			Scopes: runtimeScopes(req.Msg.GetScopes()),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.EnrolServerRuntimeResponse{ServerRuntime: serverRuntimeProto(e)}, nil
	})
}

// ListServerRuntimes lists the runtimes of the installation.
func (s ServerRuntime) ListServerRuntimes(ctx context.Context, req *connect.Request[pluxv1.ListServerRuntimesRequest]) (*connect.Response[pluxv1.ListServerRuntimesResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListServerRuntimesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		q := Query{OrderBy: "created_at", Filters: map[string]func(Item) string{
			"status": func(m Item) string { return m.(*pluxv1.ServerRuntime).GetStatus().String() },
		}}
		page := req.Msg.GetPage()
		clauses, err := q.Parse(page)
		if err != nil {
			return nil, err
		}
		// The list is the installation's, whichever organisation the caller
		// acts in.
		const scope = "installation"
		after, size, err := s.h.Pages.Request(req.Spec().Procedure, scope, page)
		if err != nil {
			return nil, err
		}
		all, err := s.h.Runtimes.List(ctx, p, after, size)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListServerRuntimesResponse{Page: &pluxv1.PageResult{}}
		var last storage.Cursor
		for _, e := range all {
			last = storage.Cursor{ID: e.ID}
			if item := serverRuntimeProto(e); q.Keep(clauses, item) {
				out.ServerRuntimes = append(out.ServerRuntimes, item)
			}
		}
		out.Page.NextPageToken = s.h.Pages.Next(req.Spec().Procedure, scope, page, len(all), size, last)
		return out, Mask(page.GetReadMask(), out.ServerRuntimes)
	})
}

// GetServerRuntime returns a runtime.
func (s ServerRuntime) GetServerRuntime(ctx context.Context, req *connect.Request[pluxv1.GetServerRuntimeRequest]) (*connect.Response[pluxv1.GetServerRuntimeResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetServerRuntimeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Runtimes.Get(ctx, p, req.Msg.GetServerRuntimeId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.GetServerRuntimeResponse{ServerRuntime: serverRuntimeProto(e)}, nil
	})
}

// SetServerRuntimeScopes replaces what a runtime may serve.
func (s ServerRuntime) SetServerRuntimeScopes(ctx context.Context, req *connect.Request[pluxv1.SetServerRuntimeScopesRequest]) (*connect.Response[pluxv1.SetServerRuntimeScopesResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.SetServerRuntimeScopesResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Runtimes.SetScopes(ctx, p, req.Msg.GetServerRuntimeId(), runtimeScopes(req.Msg.GetScopes()))
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SetServerRuntimeScopesResponse{ServerRuntime: serverRuntimeProto(e)}, nil
	})
}

// RotateServerRuntime gives a runtime new keys and a new certificate.
func (s ServerRuntime) RotateServerRuntime(ctx context.Context, req *connect.Request[pluxv1.RotateServerRuntimeRequest]) (*connect.Response[pluxv1.RotateServerRuntimeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RotateServerRuntimeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Runtimes.Rotate(ctx, p, req.Msg.GetServerRuntimeId(), req.Msg.GetRequest())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RotateServerRuntimeResponse{ServerRuntime: serverRuntimeProto(e)}, nil
	})
}

// RevokeServerRuntime ends a runtime for good.
func (s ServerRuntime) RevokeServerRuntime(ctx context.Context, req *connect.Request[pluxv1.RevokeServerRuntimeRequest]) (*connect.Response[pluxv1.RevokeServerRuntimeResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RevokeServerRuntimeResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		e, err := s.h.Runtimes.Revoke(ctx, p, req.Msg.GetServerRuntimeId(), req.Msg.GetReason())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RevokeServerRuntimeResponse{ServerRuntime: serverRuntimeProto(e)}, nil
	})
}

// RotateChannelKey gives the text channels of an app a new current key.
func (s ServerRuntime) RotateChannelKey(ctx context.Context, req *connect.Request[pluxv1.RotateChannelKeyRequest]) (*connect.Response[pluxv1.RotateChannelKeyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RotateChannelKeyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		id, err := s.h.Runtimes.RotateChannelKey(ctx, p, req.Msg.GetAppId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RotateChannelKeyResponse{KeyId: id}, nil
	})
}

// runtimeScopes converts the scopes of a request.
func runtimeScopes(in []*pluxv1.ServerRuntimeScope) []runtimes.Scope {
	out := make([]runtimes.Scope, 0, len(in))
	for _, c := range in {
		out = append(out, runtimes.Scope{OrganizationID: c.GetOrgId(), AppID: c.GetAppId()})
	}
	return out
}

// serverRuntimeProto converts a runtime.
func serverRuntimeProto(e runtimes.Enrolled) *pluxv1.ServerRuntime {
	out := &pluxv1.ServerRuntime{
		Id: e.ID, Name: e.Name, Status: pluxv1.ServerRuntimeStatus_SERVER_RUNTIME_STATUS_ACTIVE, WorkloadIdentity: e.WorkloadIdentity,
		CreatedBy: e.CreatedBy, CreatedAt: ts(e.CreatedAt), RevokedBy: e.RevokedBy, RevokedReason: e.RevokedReason,
		RevokedAt: ts(e.RevokedAt), LastSeenAt: ts(e.LastSeenAt),
	}
	if e.Status != runtimes.StatusActive {
		out.Status = pluxv1.ServerRuntimeStatus_SERVER_RUNTIME_STATUS_REVOKED
	}
	for _, c := range e.Scopes {
		out.Scopes = append(out.Scopes, &pluxv1.ServerRuntimeScope{OrgId: c.OrganizationID, AppId: c.AppID})
	}
	for _, k := range e.Keys {
		out.Keys = append(out.Keys, &pluxv1.ServerRuntimeKey{
			Generation: int32(k.Number), Thumbprint: k.Thumbprint, CertificateSha256: hex.EncodeToString(k.Certificate[:]), //nolint:gosec // G115: read from a column of this type
			Backend: runtimeKeyBackend(k.Backend), CreatedAt: ts(k.CreatedAt), FirstUsedAt: ts(k.FirstUsedAt), RetiredAt: ts(k.RetiredAt),
		})
	}
	return out
}

// runtimeKeyBackend converts the backend of a runtime's keys.
func runtimeKeyBackend(backend string) pluxv1.RuntimeKeyBackend {
	switch backend {
	case runtimeproof.BackendFile:
		return pluxv1.RuntimeKeyBackend_RUNTIME_KEY_BACKEND_FILE
	case runtimeproof.BackendVault:
		return pluxv1.RuntimeKeyBackend_RUNTIME_KEY_BACKEND_VAULT
	case runtimeproof.BackendPKCS11:
		return pluxv1.RuntimeKeyBackend_RUNTIME_KEY_BACKEND_PKCS11
	default:
		return pluxv1.RuntimeKeyBackend_RUNTIME_KEY_BACKEND_UNSPECIFIED
	}
}
