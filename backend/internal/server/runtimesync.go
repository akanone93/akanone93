// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"crypto/x509"
	"errors"
	"fmt"
	"io"
	"net/http"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimesync"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
)

// registerRuntimeSync mounts RuntimeSyncService on the internal listener,
// where only a certificate of the internal CA reaches it (SEC-043, USSD-034).
// Without server.internalListen nothing outside this process can call it.
func (s *Server) registerRuntimeSync(svc *Services) error {
	if svc.Runtimes == nil || svc.Releases == nil {
		return nil
	}
	secrets := map[runtimepb.ConnectionKind]runtimesync.Secrets{}
	if svc.Connections != nil {
		secrets[runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER] = adapterSecrets{svc.Connections}
	}
	if svc.Identities != nil {
		delegates := runtimesync.Delegates{Registry: svc.Identities}
		secrets[runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE] = delegates
		secrets[runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE] = delegates
	}
	inForce := appLimits(s.db, svc.Tenancy, s.limits)
	h, err := runtimesync.New(runtimesync.Options{
		Runtimes: svc.Runtimes, Releases: svc.Releases, Secrets: secrets, Installation: s.limits,
		Limits: func(ctx context.Context, organization, app string) (limits.Set, error) {
			return inForce(ctx, device.Identity{OrganizationID: organization, AppID: app})
		},
		Connect: []connect.HandlerOption{
			connect.WithInterceptors(s.InternalInterceptors()...),
			connect.WithReadMaxBytes(int(s.limits.Get(limits.APIRequestSize))),
		},
	})
	if err != nil {
		return fmt.Errorf("server: %w", err)
	}
	s.RegisterInternal(h.Mutual())
	s.runtimeSync = h
	return nil
}

// adapterSecrets opens the secrets of the connections to operators.
type adapterSecrets struct{ connections *connections.Service }

// ConnectionSecrets returns the secrets of a connection, which every app of
// its organisation uses.
func (a adapterSecrets) ConnectionSecrets(ctx context.Context, _ runtimepb.ConnectionKind, id string) (runtimesync.Connection, error) {
	m, err := a.connections.Material(ctx, id)
	if err != nil {
		return runtimesync.Connection{}, err //nolint:wrapcheck // a domain error
	}
	return runtimesync.Connection{Organization: m.Organization, Version: m.Version, Secrets: m.Config.Secrets}, nil
}

// runtimeSyncClient returns the client with which a ussd role in this process
// reaches the sync service without a listener. cert is the certificate the
// role is enrolled with; the service checks it, and the proof of every call,
// as if it had come over mutual TLS.
func (s *Server) runtimeSyncClient(cert *x509.Certificate) (*http.Client, error) {
	if s.runtimeSync == nil {
		return nil, errors.New("server: this process does not serve server runtimes")
	}
	return &http.Client{Transport: inProcess{s.wrap(s.runtimeSync.InProcess(cert))}}, nil
}

// inProcess is a transport that hands requests to a handler of this process.
type inProcess struct{ handler http.Handler }

// RoundTrip returns the whole answer of the handler.
func (t inProcess) RoundTrip(r *http.Request) (*http.Response, error) {
	in := r.Clone(r.Context())
	if in.Body == nil {
		in.Body = http.NoBody
	}
	defer func() { _ = in.Body.Close() }()
	w := &answer{header: http.Header{}}
	t.handler.ServeHTTP(w, in)
	w.WriteHeader(http.StatusOK)
	return &http.Response{
		Status: http.StatusText(w.status), StatusCode: w.status, Proto: "HTTP/1.1", ProtoMajor: 1, ProtoMinor: 1,
		Header: w.header, Body: io.NopCloser(&w.body), ContentLength: int64(w.body.Len()), Request: r,
	}, nil
}

// answer collects what a handler writes. The largest is one bundle, which the
// reader keeps in memory anyway.
type answer struct {
	header http.Header
	status int
	body   bytes.Buffer
}

// Header returns the headers of the answer.
func (a *answer) Header() http.Header { return a.header }

// WriteHeader sets the status, once.
func (a *answer) WriteHeader(status int) {
	if a.status == 0 {
		a.status = status
	}
}

// Write appends to the body.
func (a *answer) Write(p []byte) (int, error) {
	a.WriteHeader(http.StatusOK)
	return a.body.Write(p) //nolint:wrapcheck // a buffer does not fail
}

// Flush does nothing but send the status: a stream needs a writer that has it,
// and the reader gets the answer when it is complete.
func (a *answer) Flush() { a.WriteHeader(http.StatusOK) }
