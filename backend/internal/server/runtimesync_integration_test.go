// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"maps"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
)

// Verifies: USSD-034, SEC-043.
// The api role serves runtimes on the internal listener, where a certificate
// is required, and never on the public one. A process that runs the ussd role
// too asks it without a connection, and is authenticated all the same.
func TestRuntimeSyncIsInternal_USSD_034(t *testing.T) {
	t.Parallel()
	certFile, keyFile, pool := testIdentity(t)
	dir := t.TempDir()
	cfg := testConfig(t, "server:\n  roles: [api, worker]\n  publicBaseURL: \"https://plux.example\"\n  internalListen: \"127.0.0.1:0\"\n"+
		"  internalTLS:\n    caFile: "+certFile+"\n    certFile: "+certFile+"\n    keyFile: "+keyFile+"\n"+
		"database:\n  url: \""+storagetest.SchemaURL(t)+"\"\n"+
		"objectStorage:\n  directory: \""+filepath.Join(dir, "objects")+"\"\n"+
		"signing:\n  directory: \""+filepath.Join(dir, "keys")+"\"\n")
	built, err := Build(t.Context(), cfg, discard(), "test")
	if err != nil {
		t.Fatalf("Build: %v", err)
	}
	defer built.Close()
	s := built.Server
	own, err := tls.LoadX509KeyPair(certFile, keyFile)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(own.Certificate[0])
	if err != nil {
		t.Fatal(err)
	}
	list := func(client *http.Client, address string) error {
		ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
		defer cancel()
		_, err := runtimepbconnect.NewRuntimeSyncServiceClient(client, address).ListEnvironments(ctx, connect.NewRequest(&runtimepb.ListEnvironmentsRequest{}))
		return err
	}
	stream := func(client *http.Client, address string) error {
		ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
		defer cancel()
		got, err := runtimepbconnect.NewRuntimeSyncServiceClient(client, address).GetBundle(ctx, connect.NewRequest(&runtimepb.GetBundleRequest{}))
		if err != nil {
			return err
		}
		defer func() { _ = got.Close() }()
		for got.Receive() {
			t.Error("a runtime nobody enrolled was sent a bundle")
		}
		return got.Err()
	}
	refused := func(what string, err error) {
		t.Helper()
		if connect.CodeOf(err) != connect.CodePermissionDenied || !strings.Contains(err.Error(), plxerr.ServerRuntimeRefused.String()) {
			t.Errorf("%s: %v, want PLX-6309", what, err)
		}
	}

	internal := "https://" + serve(t, s.internal)
	with := func(certificates ...tls.Certificate) *http.Client {
		return &http.Client{Transport: &http.Transport{DisableKeepAlives: true, TLSClientConfig: &tls.Config{RootCAs: pool, Certificates: certificates, MinVersion: tls.VersionTLS13}}}
	}
	refused("on the internal listener", list(with(own), internal))
	refused("a stream on the internal listener", stream(with(own), internal))
	if err := list(with(), internal); err == nil || strings.Contains(err.Error(), plxerr.ServerRuntimeRefused.String()) {
		t.Errorf("without a certificate: %v, want no connection", err)
	}

	public := httptest.NewServer(s.Handler())
	defer public.Close()
	if err := list(public.Client(), public.URL); connect.CodeOf(err) != connect.CodeUnimplemented {
		t.Errorf("on the public listener: %v, want nothing there", err)
	}

	local, err := s.runtimeSyncClient(cert)
	if err != nil {
		t.Fatal(err)
	}
	refused("in the process", list(local, "http://api"))
	refused("a stream in the process", stream(local, "http://api"))

	if _, err := newServer(t, base).runtimeSyncClient(cert); err == nil {
		t.Error("a process without the api role serves runtimes")
	}
}

// Verifies: USSD-033.
// The secrets a runtime is sent are those of the connection as it is now,
// with the organisation that owns it.
func TestRuntimeConnectionSecrets_USSD_033(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	approvals, err := approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	svc, err := connections.New(connections.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: approvals, ResidencyRegion: "ET", AllowSimulator: true, Now: w.Clock, Limits: w.Limits,
	})
	if err != nil {
		t.Fatal(err)
	}
	secrets := map[string]string{"hmacSecret": "a shared secret of the operator, 32 bytes"}
	c, err := svc.Create(ctx, w.Owner, "http-generic", connections.Settings{
		Name: "generic", Values: map[string]string{"sessionField": "sid"}, Secrets: secrets, Networks: []string{"196.188.0.0/16"}, Region: "ET",
	})
	if err != nil {
		t.Fatal(err)
	}
	source := adapterSecrets{svc}
	kind := runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER
	got, err := source.ConnectionSecrets(ctx, kind, c.Adapter.ID)
	if err != nil || got.Organization != w.Org || got.App != "" || got.Version != c.Adapter.Version || !maps.Equal(got.Secrets, secrets) {
		t.Errorf("organisation %q, app %q, version %d with %d secrets: %v", got.Organization, got.App, got.Version, len(got.Secrets), err)
	}
	got, err = source.ConnectionSecrets(ctx, kind, w.NewID(t))
	if code, _ := plxerr.CodeOf(err); got.Secrets != nil || code != plxerr.ResourceNotFound {
		t.Errorf("an unknown connection: %v", err)
	}
}
