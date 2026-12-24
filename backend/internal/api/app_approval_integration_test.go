// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/x509"
	"net/http"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// appUsers stands in for the token exchange: a token is the device it was given
// to and the person, and is valid only from there and for approvals.
type appUsers struct{}

func (appUsers) Verify(_ context.Context, token string, b gateway.BoundTo) (gateway.User, error) {
	person, ok := strings.CutPrefix(token, b.DeviceID+"/")
	if !ok || b.Upstream != gateway.ApprovalAudience {
		return gateway.User{}, plxerr.New(plxerr.UserTokenInvalid, "the user token is not for this device")
	}
	return gateway.User{Subject: person}, nil
}

// approvalPhone is a device with an SCA key on which a person is signed in.
type approvalPhone struct {
	*testDevice
	sca *ecdsa.PrivateKey
	as  device.Identity
}

func (p *approvalPhone) user(person string) string { return p.id + "/" + person }

func (p *approvalPhone) get(t *testing.T, person string) (*pluxv1.GetAppApprovalResponse, error) {
	t.Helper()
	res, err := p.w.sca.GetAppApproval(t.Context(), bound(t, p.testDevice, pluxv1connect.ScaServiceGetAppApprovalProcedure,
		&pluxv1.GetAppApprovalRequest{DeviceId: p.id, UserToken: p.user(person)}))
	if err != nil {
		return nil, err //nolint:wrapcheck // the test reads the code
	}
	return res.Msg, nil
}

func (p *approvalPhone) answer(t *testing.T, m *pluxv1.AnswerAppApprovalRequest) error {
	t.Helper()
	_, err := p.w.sca.AnswerAppApproval(t.Context(), bound(t, p.testDevice, pluxv1connect.ScaServiceAnswerAppApprovalProcedure, m))
	return err //nolint:wrapcheck // the test reads the code
}

// approve signs what the server sent, as the device does, and sends it.
func (p *approvalPhone) approve(t *testing.T, a *pluxv1.AppApproval, person string) error {
	t.Helper()
	sum := sha256.Sum256(gateway.SigningInput(a.GetChallenge(), a.GetTransactionSummaryJcs()))
	r, s, err := ecdsa.Sign(rand.Reader, p.sca, sum[:])
	if err != nil {
		t.Fatal(err)
	}
	sig := make([]byte, 64)
	r.FillBytes(sig[:32])
	s.FillBytes(sig[32:])
	return p.answer(t, &pluxv1.AnswerAppApprovalRequest{DeviceId: p.id, UserToken: p.user(person), ApprovalId: a.GetApprovalId(), Approve: true, Signature: sig})
}

// approvalRig is an app served on a text channel and the phones of its people.
type approvalRig struct {
	w     *world
	admin caller
	app   string
	env   string
}

func newApprovalRig(t *testing.T) *approvalRig {
	t.Helper()
	w := newWorld(t)
	admin, app, envs := w.releasedApp(t)
	runtimes := pluxv1connect.NewServerRuntimeServiceClient(http.DefaultClient, w.base)
	must(runtimes.RotateChannelKey(t.Context(), req(admin, &pluxv1.RotateChannelKeyRequest{AppId: app})))(t)
	return &approvalRig{w: w, admin: admin, app: app, env: envs["production"]}
}

func (r *approvalRig) exec(t *testing.T, sql string, args ...any) {
	t.Helper()
	if err := r.w.db.InTx(t.Context(), storage.Tenant{OrganizationID: r.admin.org}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
}

// phone registers an attested Android device with an SCA key.
func (r *approvalRig) phone(t *testing.T) *approvalPhone {
	t.Helper()
	d := r.w.registerAndroid(t, r.app, "1.0.0")
	d.refresh(t)
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	der, err := x509.MarshalPKIXPublicKey(&key.PublicKey)
	if err != nil {
		t.Fatal(err)
	}
	r.exec(t, `INSERT INTO device_sca_keys (device_id, organization_id, public_key, jkt, key_storage, attestation_provider) VALUES ($1, $2, $3, 'jkt', 'strongbox', 'key_attestation')`,
		d.id, r.admin.org, der)
	return &approvalPhone{testDevice: d, sca: key, as: device.Identity{
		DeviceID: d.id, OrganizationID: r.admin.org, AppID: r.app, EnvironmentID: r.env, Assurance: "AL2",
	}}
}

// signIn has the token exchange prove who is signed in on a phone.
func (r *approvalRig) signIn(t *testing.T, p *approvalPhone, person string) {
	t.Helper()
	if err := r.w.inApp.SignedIn(t.Context(), p.as, person, time.Now().Add(10*time.Minute)); err != nil {
		t.Fatal(err)
	}
}

// dial has the text channel ask for the approval of a transfer by Hana.
func (r *approvalRig) dial(t *testing.T) bool {
	t.Helper()
	ok, err := r.w.inApp.Approved(t.Context(), inapp.Action{
		OrganizationID: r.admin.org, AppID: r.app, EnvironmentID: r.env, Runtime: "rt-1", Person: "hana",
		DataSource: "core", Operation: "transfer", Summary: []byte(`{"amount":"100.00","currency":"ETB","payee":"1000200030"}`),
	})
	if err != nil {
		t.Fatal(err)
	}
	return ok
}

// Verifies: USSD-028.
// The person approves on their phone what they started by USSD, and the next
// call does it, once.
func TestInAppApproval_USSD_028(t *testing.T) {
	t.Parallel()
	r := newApprovalRig(t)
	phone := r.phone(t)
	if out, err := phone.get(t, "hana"); err != nil || out.GetAsked() || out.GetApproval() != nil {
		t.Fatalf("an app that never asked: %v (%v)", out, err)
	}
	if r.dial(t) {
		t.Fatal("an action nobody approved is allowed")
	}
	// The server learns who is signed in from the token exchange only.
	if out, err := phone.get(t, "hana"); err != nil || !out.GetUserTokenRequired() || out.GetApproval() != nil {
		t.Fatalf("a person the exchange did not prove: %v (%v)", out, err)
	}
	r.signIn(t, phone, "hana")
	out, err := phone.get(t, "hana")
	a := out.GetApproval()
	if err != nil || len(a.GetChallenge()) != 32 || a.GetDataSource() != "core" || a.GetOperation() != "transfer" ||
		!strings.Contains(string(a.GetTransactionSummaryJcs()), `"100.00"`) || !a.GetExpiresAt().AsTime().After(time.Now()) {
		t.Fatalf("what waits: %v", err)
	}
	if err := phone.approve(t, a, "hana"); err != nil {
		t.Fatalf("approve: %v", err)
	}
	if err := phone.approve(t, a, "hana"); err == nil {
		t.Error("an answered approval was answered again")
	}
	if !r.dial(t) {
		t.Error("the approved action is refused")
	}
	if r.dial(t) {
		t.Error("one approval allows two actions")
	}
}

// Verifies: USSD-028.
// Nobody else sees or answers it, and signing out ends it.
func TestInAppApprovalRefused_USSD_028(t *testing.T) {
	t.Parallel()
	r := newApprovalRig(t)
	hers, his := r.phone(t), r.phone(t)
	r.dial(t)
	r.signIn(t, hers, "hana")
	r.signIn(t, his, "dawit")
	out, err := hers.get(t, "hana")
	if err != nil || out.GetApproval() == nil {
		t.Fatalf("what waits for her: %v", err)
	}
	a := out.GetApproval()

	if out, err := his.get(t, "dawit"); err != nil || out.GetApproval() != nil {
		t.Errorf("another person sees it (%v)", err)
	}
	if out, err := his.get(t, "hana"); err == nil && out.GetApproval() != nil {
		t.Error("a person sees it by claiming to be her")
	}
	if err := his.approve(t, a, "dawit"); err == nil {
		t.Error("another person approved it")
	}
	_, err = r.w.sca.GetAppApproval(t.Context(), bound(t, his.testDevice, pluxv1connect.ScaServiceGetAppApprovalProcedure,
		&pluxv1.GetAppApprovalRequest{DeviceId: hers.id, UserToken: hers.user("hana")}))
	if codeOf(err) != connect.CodePermissionDenied {
		t.Errorf("a device that asks for another one: %v", err)
	}
	_, err = r.w.sca.GetAppApproval(t.Context(), connect.NewRequest(&pluxv1.GetAppApprovalRequest{DeviceId: hers.id}))
	if codeOf(err) != connect.CodeUnauthenticated {
		t.Errorf("a call without a proof: %v", err)
	}

	r.exec(t, `UPDATE devices SET assurance_level = 'AL1' WHERE id = $1`, hers.id)
	hers.refresh(t)
	if out, err := hers.get(t, "hana"); err == nil && out.GetApproval() != nil {
		t.Error("a device below AL2 sees it")
	}
	if err := hers.approve(t, a, "hana"); err == nil {
		t.Error("a device below AL2 approved it")
	}
	r.exec(t, `UPDATE devices SET assurance_level = 'AL2' WHERE id = $1`, hers.id)
	hers.refresh(t)

	if _, err := r.w.sca.EndAppApprovals(t.Context(), bound(t, hers.testDevice, pluxv1connect.ScaServiceEndAppApprovalsProcedure,
		&pluxv1.EndAppApprovalsRequest{DeviceId: hers.id})); err != nil {
		t.Fatalf("sign out: %v", err)
	}
	if out, err := hers.get(t, "hana"); err != nil || !out.GetUserTokenRequired() || out.GetApproval() != nil {
		t.Errorf("a phone nobody is signed in on: %v (%v)", out.GetUserTokenRequired(), err)
	}
	if err := hers.approve(t, a, "hana"); err == nil {
		t.Error("a phone nobody is signed in on approved it")
	}

	r.signIn(t, hers, "hana")
	if err := hers.answer(t, &pluxv1.AnswerAppApprovalRequest{DeviceId: hers.id, UserToken: hers.user("hana"), ApprovalId: a.GetApprovalId()}); err != nil {
		t.Fatalf("decline: %v", err)
	}
	if out, err := hers.get(t, "hana"); err != nil || out.GetApproval() != nil {
		t.Errorf("a declined request still waits (%v)", err)
	}
	if r.dial(t) {
		t.Error("a declined action is allowed")
	}
}
