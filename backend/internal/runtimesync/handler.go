// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync

import (
	"context"
	"crypto/x509"
	"errors"
	"net/http"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Secrets opens the secrets of connections.
type Secrets interface {
	// ConnectionSecrets returns a connection with its secrets opened. It makes
	// no check of who asks.
	ConnectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (Connection, error)
}

// Connection is a connection with its secrets opened.
type Connection struct {
	// Organization owns the connection. App and Environment are the ones it
	// belongs to, or empty for one that the whole organisation uses.
	Organization, App, Environment string
	// Version is that of the configuration the secrets belong to.
	Version int64
	// Secrets are the secrets by their names.
	Secrets map[string]string
}

// String hides the secrets.
func (Connection) String() string { return "connection:redacted" }

// GoString hides the secrets from %#v.
func (Connection) GoString() string { return "connection:redacted" }

// Options are what a Handler answers with. Runtimes, Releases, Installation and
// Limits are required.
type Options struct {
	// Runtimes authenticates the calls; it must have a replay cache.
	Runtimes *runtimes.Service
	Releases *release.Service
	// Secrets are the kinds of connections this server knows. A connection of
	// another kind does not exist.
	Secrets map[runtimepb.ConnectionKind]Secrets
	// Installation are the limits of the installation, and Limits returns those
	// in force for an app, which its administrators may have lowered (LIM-002).
	Installation limits.Set
	Limits       func(ctx context.Context, organization, app string) (limits.Set, error)
	// Connect are the options of the handler, such as the interceptors that
	// translate domain errors.
	Connect []connect.HandlerOption
}

// Handler serves RuntimeSyncService. It is safe for concurrent use.
type Handler struct {
	o    Options
	path string
	rpc  http.Handler
}

var _ runtimepbconnect.RuntimeSyncServiceHandler = (*Handler)(nil)

// New returns the handler.
func New(o Options) (*Handler, error) {
	if o.Runtimes == nil || o.Releases == nil || o.Installation.IsZero() || o.Limits == nil {
		return nil, errors.New("runtimesync: the registry of runtimes, the releases and the limits are required")
	}
	h := &Handler{o: o}
	h.path, h.rpc = runtimepbconnect.NewRuntimeSyncServiceHandler(h, o.Connect...)
	return h, nil
}

// certificateKey is the context key of the certificate a call is made with. It
// is not exported, so nothing outside this package can name a certificate.
type certificateKey struct{}

// Mutual returns the path of the service and its handler for a listener that
// requires and verifies client certificates (SEC-043). A connection without
// one is refused as an unknown runtime is.
func (h *Handler) Mutual() (string, http.Handler) {
	return h.path, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.TLS != nil && len(r.TLS.PeerCertificates) > 0 {
			r = r.WithContext(context.WithValue(r.Context(), certificateKey{}, r.TLS.PeerCertificates[0]))
		}
		h.rpc.ServeHTTP(w, r)
	})
}

// InProcess returns a handler for the runtime of a process that runs the api
// role too. There is no connection between them that could carry the
// certificate, so the process names the one its runtime is configured with. It
// must not be served on a listener. Everything else is checked as for any
// other runtime.
func (h *Handler) InProcess(cert *x509.Certificate) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h.rpc.ServeHTTP(w, r.WithContext(context.WithValue(r.Context(), certificateKey{}, cert)))
	})
}

// authenticate identifies the runtime that makes a call (USSD-031).
func (h *Handler) authenticate(ctx context.Context, r connect.AnyRequest) (runtimes.Runtime, error) {
	return h.authenticateCall(ctx, r.Header(), r.Spec().Procedure)
}

func (h *Handler) authenticateCall(ctx context.Context, header http.Header, procedure string) (runtimes.Runtime, error) {
	cert, _ := ctx.Value(certificateKey{}).(*x509.Certificate)
	return h.o.Runtimes.Authenticate(ctx, header.Get(runtimeproof.HeaderRuntimeID), cert, header.Get(runtimeproof.Header), procedure) //nolint:wrapcheck // a domain error
}

// place identifies the runtime and makes sure that it serves the app in the
// environment. It returns the organisation of the app.
func (h *Handler) place(ctx context.Context, r connect.AnyRequest, app, environment string) (rt runtimes.Runtime, organization string, err error) {
	if rt, err = h.authenticate(ctx, r); err != nil {
		return runtimes.Runtime{}, "", err
	}
	if organization, err = h.o.Runtimes.Organization(ctx, rt, app); err != nil {
		return runtimes.Runtime{}, "", err //nolint:wrapcheck // a domain error
	}
	return rt, organization, h.o.Runtimes.CheckBackend(ctx, rt, organization, app, environment) //nolint:wrapcheck // a domain error
}
