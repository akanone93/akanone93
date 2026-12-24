// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"io"
	"log/slog"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// Verifies: USSD-001, USSD-011, SRV-007.
// A process that runs only the ussd role starts with its own database user
// and without a main database, answers its probes on the gateways' listener,
// knows no gateway, verifies the certificate a gateway presents, and stops.
func TestUSSDRoleRunsAlone_USSD_001(t *testing.T) {
	t.Parallel()
	database := storagetest.SchemaURL(t)
	certFile, keyFile, pool := testIdentity(t)
	strangerCert, strangerKey, _ := testIdentity(t)
	addr := freeAddr(t)
	cfg := testConfig(t, "server:\n  roles: [ussd]\n"+
		// Nothing listens there: the role is up, and not ready.
		"cache:\n  backend: valkey\n  valkeyURL: \"valkey://127.0.0.1:1\"\n"+
		"signing:\n  directory: \""+t.TempDir()+"\"\n"+
		"ussd:\n  listen: \""+addr+"\"\n  tls: {certFile: "+certFile+", keyFile: "+keyFile+", clientCAFile: "+certFile+"}\n"+
		"  internalTLS: {caFile: "+certFile+", certFile: "+certFile+", keyFile: "+keyFile+"}\n"+
		"  apiURL: https://127.0.0.1:1\n  gatewayURL: https://127.0.0.1:1\n  databaseURL: \""+database+"\"\n")
	log := &logged{}
	built, err := Build(t.Context(), cfg, log.logger(), "test")
	if err != nil {
		t.Fatalf("Build: %v", err)
	}
	defer built.Close()
	if built.Server.db != nil || built.Server.objects != nil || built.Server.jobs != nil || built.Server.http != nil {
		t.Error("the process holds more than the role needs")
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { done <- built.Server.Run(ctx) }()

	get := func(path string, certificates ...tls.Certificate) (int, []byte, error) {
		client := &http.Client{Timeout: 10 * time.Second, Transport: &http.Transport{
			DisableKeepAlives: true,
			TLSClientConfig: &tls.Config{RootCAs: pool, MinVersion: tls.VersionTLS13, GetClientCertificate: func(*tls.CertificateRequestInfo) (*tls.Certificate, error) {
				if len(certificates) == 0 {
					return &tls.Certificate{}, nil
				}
				return &certificates[0], nil
			}},
		}}
		req, err := http.NewRequestWithContext(ctx, http.MethodGet, "https://"+addr+path, http.NoBody)
		if err != nil {
			return 0, nil, err
		}
		res, err := client.Do(req)
		if err != nil {
			return 0, nil, err
		}
		defer func() { _ = res.Body.Close() }()
		body, err := io.ReadAll(res.Body)
		return res.StatusCode, body, err
	}
	for deadline := time.Now().Add(20 * time.Second); ; time.Sleep(10 * time.Millisecond) {
		status, _, err := get("/livez")
		if err == nil && status == http.StatusOK {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("the listener never came up: %d, %v", status, err)
		}
	}
	var ready struct{ Checks map[string]string }
	if status, body, err := get("/readyz"); err != nil || status != http.StatusServiceUnavailable || json.Unmarshal(body, &ready) != nil {
		t.Errorf("/readyz: %d, %v", status, err)
	}
	if c := ready.Checks; len(c) != 4 || c["ussdRuntime"] != "unavailable" || c["ussd"] != "ok" || c["ussdPostgres"] != "ok" || c["cache"] != "unavailable" {
		t.Errorf("checks = %v", ready.Checks)
	}
	if request, err := runtimeproof.ParseEnrolment(log.enrolment()); err != nil || request.Backend != runtimeproof.BackendFile {
		t.Errorf("the enrolment request in the log: %v", err)
	}
	own, err := tls.LoadX509KeyPair(certFile, keyFile)
	if err != nil {
		t.Fatal(err)
	}
	if status, body, err := get("/ussd/v1/gateways/none/", own); err != nil || status != http.StatusNotFound || len(body) != 0 {
		t.Errorf("an unknown gateway: %d %q, %v", status, body, err)
	}
	stranger, err := tls.LoadX509KeyPair(strangerCert, strangerKey)
	if err != nil {
		t.Fatal(err)
	}
	if status, _, err := get("/livez", stranger); err == nil {
		t.Errorf("a certificate of another authority is accepted: %d", status)
	}
	cancel()
	select {
	case err := <-done:
		if err != nil {
			t.Errorf("Run: %v", err)
		}
	case <-time.After(20 * time.Second):
		t.Fatal("Run did not return after shutdown")
	}
}

// Verifies: USSD-011.
// A listener without usable files does not start with less protection.
func TestUSSDGatewayTLS_USSD_011(t *testing.T) {
	t.Parallel()
	certFile, keyFile, _ := testIdentity(t)
	empty := filepath.Join(t.TempDir(), "empty.crt")
	if err := os.WriteFile(empty, []byte("no certificate"), 0o600); err != nil {
		t.Fatal(err)
	}
	for name, c := range map[string]config.USSDTLS{
		"no key":                       {CertFile: certFile, KeyFile: empty},
		"no file of authorities":       {CertFile: certFile, KeyFile: keyFile, ClientCAFile: empty + ".missing"},
		"no authority in the file":     {CertFile: certFile, KeyFile: keyFile, ClientCAFile: empty},
		"no certificate where it says": {CertFile: empty + ".missing", KeyFile: keyFile},
	} {
		if _, err := gatewayTLS(c); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
	if c, err := gatewayTLS(config.USSDTLS{CertFile: certFile, KeyFile: keyFile}); err != nil || c.ClientAuth != tls.NoClientCert || c.MinVersion != tls.VersionTLS13 {
		t.Errorf("without authorities: %v", err)
	}
}

// Verifies: USSD-001, USSD-031.
// A runtime that is not enrolled ends every session with PLX-4501 and refuses
// reports.
func TestUSSDRoleWithoutSessions_USSD_031(t *testing.T) {
	t.Parallel()
	db := storagetest.Open(t)
	_, err := noSessions{}.HandleUSSD(t.Context(), adapter.Event{Kind: adapter.EventBegin})
	if got, ok := plxerr.CodeOf(err); !ok || got != plxerr.TextSessionStateUnavailable {
		t.Errorf("a session: %v", err)
	}
	if err := (noSessions{}).HandleDelivery(t.Context(), adapter.DeliveryReport{}); err == nil {
		t.Error("a report is accepted")
	}

	// Beside the api role, without a user of its own, the role shares the
	// process's connections.
	var closers closeStack
	cfg := testConfig(t, base+"ussd:\n  listen: \":8447\"\n")
	if got, err := openUSSD(t.Context(), cfg, discard(), db, &closers); err != nil || got != (*storage.DB)(nil) {
		t.Errorf("a process without the role opens %v, %v", got, err)
	}
	cfg.Server.Roles = append(cfg.Server.Roles, config.RoleUSSD)
	if got, err := openUSSD(t.Context(), cfg, discard(), db, &closers); err != nil || got != db || len(closers.fns) != 0 {
		t.Errorf("the role does not share the connections: %v", err)
	}
}

// logged keeps what a process logs.
type logged struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

// Write keeps a line.
func (l *logged) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.buf.Write(p)
}

func (l *logged) logger() *slog.Logger { return slog.New(slog.NewJSONHandler(l, nil)) }

func (l *logged) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.buf.String()
}

// enrolment is the enrolment request in the log, or empty.
func (l *logged) enrolment() string {
	for line := range strings.Lines(l.String()) {
		var entry struct{ EnrolmentRequest string }
		if json.Unmarshal([]byte(line), &entry) == nil && entry.EnrolmentRequest != "" {
			return entry.EnrolmentRequest
		}
	}
	return ""
}
