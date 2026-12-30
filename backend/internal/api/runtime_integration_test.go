// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/x509"
	"encoding/hex"
	"math/big"
	"net/http"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

// enrolmentRequest returns the request a new runtime logs, and its
// certificate.
func enrolmentRequest(t *testing.T) (string, *x509.Certificate) {
	t.Helper()
	keys, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	template := &x509.Certificate{SerialNumber: big.NewInt(1), DNSNames: []string{"ussd.bank.example"}}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	request, err := runtimeproof.NewEnrolment(context.Background(), keys, cert, runtimeproof.BackendVault, time.Now())
	if err != nil {
		t.Fatal(err)
	}
	return request, cert
}

// Verifies: USSD-031.
// Through the API an installation administrator enrols a runtime, sees it,
// changes what it serves, rotates its keys and revokes it.
func TestServerRuntimesThroughTheAPI_USSD_031(t *testing.T) {
	f := newMatrixFixture(t)
	ctx := context.Background()
	owner, client := f.owner(), pluxv1connect.NewServerRuntimeServiceClient(http.DefaultClient, f.w.base)
	request, cert := enrolmentRequest(t)
	in := &pluxv1.EnrolServerRuntimeRequest{
		Request: request, Name: "nairobi", WorkloadIdentity: "ussd.bank.example", Scopes: []*pluxv1.ServerRuntimeScope{{OrgId: f.org, AppId: f.app}},
	}
	e := must(client.EnrolServerRuntime(ctx, req(owner, in)))(t).GetServerRuntime()
	fingerprint := runtimeproof.Fingerprint(cert)
	if e.GetName() != "nairobi" || e.GetStatus() != pluxv1.ServerRuntimeStatus_SERVER_RUNTIME_STATUS_ACTIVE || e.GetWorkloadIdentity() != "ussd.bank.example" ||
		len(e.GetScopes()) != 1 || e.GetScopes()[0].GetAppId() != f.app || e.GetRevokedAt() != nil || e.GetLastSeenAt() != nil {
		t.Errorf("the enrolled runtime = %+v", e)
	}
	if len(e.GetKeys()) != 1 || e.GetKeys()[0].GetBackend() != pluxv1.RuntimeKeyBackend_RUNTIME_KEY_BACKEND_VAULT ||
		e.GetKeys()[0].GetCertificateSha256() != hex.EncodeToString(fingerprint[:]) || e.GetKeys()[0].GetRetiredAt() != nil {
		t.Errorf("the keys of the enrolled runtime = %+v", e.GetKeys())
	}
	_, err := client.EnrolServerRuntime(ctx, req(owner, in))
	if code := codeOf(err); code != connect.CodeAlreadyExists {
		t.Errorf("a second enrolment with the same request: %v", code)
	}

	if e = must(client.SetServerRuntimeScopes(ctx, req(owner, &pluxv1.SetServerRuntimeScopesRequest{
		ServerRuntimeId: e.GetId(), Scopes: []*pluxv1.ServerRuntimeScope{{OrgId: f.org}},
	})))(t).GetServerRuntime(); len(e.GetScopes()) != 1 || e.GetScopes()[0].GetAppId() != "" {
		t.Errorf("the scopes = %+v", e.GetScopes())
	}
	next, _ := enrolmentRequest(t)
	if e = must(client.RotateServerRuntime(ctx, req(owner, &pluxv1.RotateServerRuntimeRequest{ServerRuntimeId: e.GetId(), Request: next})))(t).GetServerRuntime(); len(e.GetKeys()) != 2 || e.GetKeys()[0].GetGeneration() != 2 || e.GetKeys()[1].GetRetiredAt() == nil {
		t.Errorf("the keys after a rotation = %+v", e.GetKeys())
	}
	if e = must(client.RevokeServerRuntime(ctx, req(owner, &pluxv1.RevokeServerRuntimeRequest{ServerRuntimeId: e.GetId(), Reason: "moved"})))(t).GetServerRuntime(); e.GetStatus() != pluxv1.ServerRuntimeStatus_SERVER_RUNTIME_STATUS_REVOKED || e.GetRevokedReason() != "moved" || e.GetRevokedAt() == nil {
		t.Errorf("the revoked runtime = %+v", e)
	}
	if got := must(client.GetServerRuntime(ctx, req(owner, &pluxv1.GetServerRuntimeRequest{ServerRuntimeId: e.GetId()})))(t).GetServerRuntime(); got.GetRevokedReason() != "moved" {
		t.Errorf("reading it = %+v", got)
	}
	for filter, want := range map[string]int{"": 1, `status = "SERVER_RUNTIME_STATUS_REVOKED"`: 1, `status = "SERVER_RUNTIME_STATUS_ACTIVE"`: 0} {
		list := must(client.ListServerRuntimes(ctx, req(owner, &pluxv1.ListServerRuntimesRequest{Page: &pluxv1.Page{Filter: filter}})))(t)
		if len(list.GetServerRuntimes()) != want {
			t.Errorf("the list with the filter %q has %d runtimes, want %d", filter, len(list.GetServerRuntimes()), want)
		}
	}
}
