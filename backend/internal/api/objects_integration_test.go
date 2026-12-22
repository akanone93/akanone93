// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/device/devicetest"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// objectRoute answers with the audience access decides, where the server
// answers with the object's bytes.
func objectRoute(access api.ObjectAccess) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		sum, err := hex.DecodeString(r.PathValue("sum"))
		if err != nil {
			http.NotFound(w, r)
			return
		}
		switch access.Decide(w, r, objects.Kind(r.PathValue("kind")), sum) {
		case api.ObjectAnswered:
		case api.ObjectAnyone:
			_, _ = io.WriteString(w, "anyone")
		case api.ObjectCaller:
			_, _ = io.WriteString(w, "caller")
		default:
			http.NotFound(w, r)
		}
	})
}

// objectPath is the route of an object.
func objectPath(kind objects.Kind, sum []byte) string {
	h := hex.EncodeToString(sum)
	return "/v1/objects/" + string(kind) + "/" + h[:2] + "/" + h
}

// download asks for an object with the headers given.
func (w *world) download(t *testing.T, method, path string, h http.Header) (int, string, http.Header) {
	t.Helper()
	r, err := http.NewRequestWithContext(t.Context(), method, w.base+path, nil)
	if err != nil {
		t.Fatal(err)
	}
	if h != nil {
		r.Header = h
	}
	res, err := http.DefaultClient.Do(r)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close() //nolint:errcheck // a test
	body, err := io.ReadAll(res.Body)
	if err != nil {
		t.Fatal(err)
	}
	return res.StatusCode, strings.TrimSpace(string(body)), res.Header
}

// signed are the headers of a device's download, its proof changed by tweak.
func (d *testDevice) signed(t *testing.T, path string, tweak func(*devicetest.Proof)) http.Header {
	t.Helper()
	p := devicetest.Proof{Method: http.MethodGet, URL: d.w.base + path, AccessToken: d.token, Nonce: d.w.deviceAuth.Nonces.Current()}
	if tweak != nil {
		tweak(&p)
	}
	return header("DPoP "+d.token, devicetest.SignProof(t, d.key, p))
}

// headers are the headers of a person's download.
func (c caller) headers() http.Header { return req(c, &pluxv1.GetAssetRequest{}).Header().Clone() }

// expect checks the answer to a download: "anyone" and "caller" for an
// object served, "absent" for the answer of one that does not exist.
func (w *world) expect(t *testing.T, who, path string, h http.Header, want string) {
	t.Helper()
	status, body, got := w.download(t, http.MethodGet, path, h)
	answer := body
	if status == http.StatusNotFound && body == "404 page not found" {
		answer = "absent"
	}
	if answer != want {
		t.Errorf("%s: %d %q (%s), want %q", who, status, body, got.Get("WWW-Authenticate"), want)
	}
}

// tenantSQL runs one statement as an organisation.
func (w *world) tenantSQL(t *testing.T, org, statement string, args ...any) {
	t.Helper()
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		tag, err := tx.Exec(ctx, statement, args...)
		if err == nil && tag.RowsAffected() == 0 {
			return errors.New("the statement changed no row")
		}
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
}

// releasedFile returns the hash of a file the released app names and of
// the bundle that names it.
func (w *world) releasedFile(t *testing.T, org string) (file, bundle []byte) {
	t.Helper()
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT a.sha256, v.bundle_sha256 FROM plugin_version_assets a JOIN plugin_versions v ON v.id = a.plugin_version_id
			ORDER BY a.sha256 LIMIT 1`).Scan(&file, &bundle) //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	return file, bundle
}

// setConfidentialBundles changes production's confidentialBundles setting.
func (w *world) setConfidentialBundles(t *testing.T, c caller, app, env, value string) {
	t.Helper()
	must(w.secAdmin.SetSecurityConfig(t.Context(), req(c, &pluxv1.SetSecurityConfigRequest{
		AppId: app, EnvironmentId: env, Profile: "standard", OverridesJson: []byte(`{"confidentialBundles":"` + value + `"}`),
	})))(t)
	w.runPublishes(t)
}

// Verifies: DEP-041, AST-001, SEC-020, SEC-021, SEC-022, SEC-023, SEC-053.
// A plain release's objects go to anyone, whatever credentials come with
// the request. Once its environment requires confidential bundles, the
// file goes only to a device of that environment that qualifies for the
// content key, and only with a fresh proof for this very request; the
// plain bundle goes to no device. Whoever may not have an object is
// answered as for one that does not exist, and a refused credential is
// answered the same whether or not it does.
func TestObjectAccessOfDevices(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	admin, app, envs := w.releasedApp(t)
	sum, bundleSum := w.releasedFile(t, admin.org)
	file, plain, absent := objectPath(objects.KindAsset, sum), objectPath(objects.KindBundle, bundleSum), objectPath(objects.KindAsset, make([]byte, 32))
	dev := w.registerAndroid(t, app, "1.0.0")
	dev.refresh(t)

	w.expect(t, "anyone, a released file", file, nil, "anyone")
	w.expect(t, "anyone, a released bundle", plain, nil, "anyone")
	w.expect(t, "anyone, an absent file", absent, nil, "absent")
	w.expect(t, "a public file with a bad credential", file, header("DPoP garbage", "garbage"), "anyone")
	if _, _, h := w.download(t, http.MethodGet, file, dev.signed(t, file, nil)); h.Get("DPoP-Nonce") != "" {
		t.Error("the answer with a public object carries a nonce, and so is no answer for a shared cache")
	}

	w.setConfidentialBundles(t, admin, app, envs["production"], "required")
	w.expect(t, "anyone, a confidential file", file, nil, "absent")
	w.expect(t, "anyone, a confidential bundle", plain, nil, "absent")
	w.expect(t, "a device without a key-agreement key", file, dev.signed(t, file, nil), "absent")
	_, agreement := devicetest.NewKey(t)
	w.tenantSQL(t, admin.org, `UPDATE devices SET agreement_public_key = $2, assurance_level = 'AL3' WHERE id = $1`, storage.MustUUID(dev.id), agreement)
	w.expect(t, "a device that qualifies", file, dev.signed(t, file, nil), "caller")
	w.expect(t, "a device that qualifies, the plain bundle", plain, dev.signed(t, plain, nil), "absent")
	w.expect(t, "a device that qualifies, an absent file", absent, dev.signed(t, absent, nil), "absent")
	other := w.registerDevelopment(t, app)
	other.refresh(t)
	w.expect(t, "a device of another environment", file, other.signed(t, file, nil), "absent")
	status, _, h := w.download(t, http.MethodHead, file, dev.signed(t, file, func(p *devicetest.Proof) { p.Method = http.MethodHead }))
	if status != http.StatusOK || h.Get("DPoP-Nonce") == "" {
		t.Errorf("a HEAD request: %d, nonce %q", status, h.Get("DPoP-Nonce"))
	}

	const (
		useNonce     = `DPoP error="use_dpop_nonce"`
		invalidProof = `DPoP error="invalid_dpop_proof"`
		invalidToken = `DPoP error="invalid_token"` //nolint:gosec // G101: a WWW-Authenticate challenge, not a credential
	)
	refused := func(name, challenge, reason string, headers func(path string) http.Header) {
		t.Helper()
		var bodies []string
		for _, path := range []string{file, absent} {
			status, body, h := w.download(t, http.MethodGet, path, headers(path))
			if status != http.StatusUnauthorized || h.Get("WWW-Authenticate") != challenge || h.Get("DPoP-Nonce") == "" || h.Get("Cache-Control") != "private, no-store" {
				t.Errorf("%s: %d %q, headers %v, want 401 with %s", name, status, body, h, challenge)
			}
			var said struct{ Code, Reason, Message string }
			if err := json.Unmarshal([]byte(body), &said); err != nil || said.Reason != reason || said.Message == "" || !strings.HasPrefix(said.Code, "PLX-") {
				t.Errorf("%s: the body %q (%v), want reason %s", name, body, err, reason)
			}
			bodies = append(bodies, body)
		}
		if bodies[0] != bodies[1] {
			t.Errorf("%s: a stored object is told from an absent one: %q and %q", name, bodies[0], bodies[1])
		}
	}
	tweaked := func(tweak func(*devicetest.Proof)) func(string) http.Header {
		return func(path string) http.Header { return dev.signed(t, path, tweak) }
	}
	refused("no proof", invalidProof, "DPOP_PROOF_INVALID", func(string) http.Header { return header("DPoP "+dev.token, "") })
	refused("the proof of a call", invalidProof, "DPOP_PROOF_INVALID", tweaked(func(p *devicetest.Proof) { p.Method = http.MethodPost }))
	refused("a proof for another object", invalidProof, "DPOP_PROOF_INVALID", tweaked(func(p *devicetest.Proof) { p.URL = w.base + plain }))
	refused("a proof not bound to the token", invalidProof, "DPOP_PROOF_INVALID", tweaked(func(p *devicetest.Proof) { p.AccessToken = "" }))
	refused("an old proof", invalidProof, "DPOP_PROOF_INVALID", tweaked(func(p *devicetest.Proof) { p.IssuedAt = time.Now().Add(-10 * time.Minute) }))
	refused("no nonce", useNonce, "DPOP_NONCE_REQUIRED", tweaked(func(p *devicetest.Proof) { p.Nonce = "" }))
	refused("another device's proof", invalidProof, "TOKEN_BINDING_MISMATCH", func(path string) http.Header {
		return header("DPoP "+dev.token, other.signed(t, path, func(p *devicetest.Proof) { p.AccessToken = dev.token }).Get("DPoP"))
	})
	refused("a bad token", invalidToken, "ACCESS_TOKEN_INVALID", func(path string) http.Header {
		return header("DPoP garbage", dev.signed(t, path, nil).Get("DPoP"))
	})
	used := map[string]http.Header{file: dev.signed(t, file, nil), absent: dev.signed(t, absent, nil)}
	for path, h := range used {
		w.download(t, http.MethodGet, path, h.Clone())
	}
	refused("a proof used before", invalidProof, "DPOP_REPLAY", func(path string) http.Header { return used[path].Clone() })

	must(w.device.RevokeDevice(t.Context(), req(admin, &pluxv1.RevokeDeviceRequest{DeviceId: dev.id, Reason: "stolen"})))(t)
	refused("a revoked device", invalidToken, "DEVICE_REVOKED", tweaked(nil))
}

// Verifies: DEV-010, AST-001, SEC-021.
// A file only a dev session's draft names goes to the device paired with
// the session, and no longer once the session has ended: not to anyone, to
// another device of the environment, or to one of another environment.
func TestObjectAccessOfDevSessions_DEV_010(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	admin, app, envs := w.appOnly(t)
	created := must(w.devSession.CreateSession(t.Context(), req(admin, &pluxv1.DevSessionServiceCreateSessionRequest{AppId: app, EnvironmentId: envs["development"]})))(t)
	session := created.GetSession().GetId()
	paired, stranger, production := w.registerDevelopment(t, app), w.registerDevelopment(t, app), w.registerAndroid(t, app, "1.0.0")
	for _, d := range []*testDevice{paired, stranger, production} {
		d.refresh(t)
	}
	must(w.devSession.Pair(t.Context(), bound(t, paired, pluxv1connect.DevSessionServicePairProcedure, &pluxv1.DevSessionServicePairRequest{
		PairingToken: created.GetPairing().GetToken(), Name: "linux box", Platform: "linux", RuntimeVersion: "1.0.0",
	})))(t)
	sum := []byte("the hash of a file of the draft.")
	w.tenantSQL(t, admin.org, `INSERT INTO dev_session_assets (session_id, organization_id, sha256) VALUES ($1, $2, $3)`, storage.MustUUID(session), storage.MustUUID(admin.org), sum)
	file := objectPath(objects.KindAsset, sum)

	w.expect(t, "anyone", file, nil, "absent")
	w.expect(t, "the paired device", file, paired.signed(t, file, nil), "caller")
	w.expect(t, "the paired device, as a bundle", objectPath(objects.KindBundle, sum), paired.signed(t, objectPath(objects.KindBundle, sum), nil), "absent")
	w.expect(t, "an unpaired device", file, stranger.signed(t, file, nil), "absent")
	w.expect(t, "a device of production", file, production.signed(t, file, nil), "absent")
	must(w.devSession.EndSession(t.Context(), req(admin, &pluxv1.DevSessionServiceEndSessionRequest{SessionId: session})))(t)
	w.expect(t, "the paired device once the session has ended", file, paired.signed(t, file, nil), "absent")
}

// Verifies: AST-001, DEP-041, SEC-101, SRV-022, GOV-001, SRV-064.
// A person reads the files of the apps they may read with their session
// and its CSRF token or with an access token. Without the CSRF token they
// are refused as on every call; a person of another organisation, one
// without the permission and one naming an organisation they are not in
// get the answer of an absent object.
func TestObjectAccessOfPeople(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	admin, app, _ := w.releasedApp(t)
	sum, bundleSum := w.releasedFile(t, admin.org)
	w.setConfidentialBundles(t, admin, app, w.environment(t, admin, app, "production"), "required")
	file, bundle, absent := objectPath(objects.KindAsset, sum), objectPath(objects.KindBundle, bundleSum), objectPath(objects.KindAsset, make([]byte, 32))

	w.expect(t, "anyone", file, nil, "absent")
	w.expect(t, "the administrator, a file", file, admin.headers(), "caller")
	w.expect(t, "the administrator, a confidential bundle", bundle, admin.headers(), "caller")
	w.expect(t, "the administrator, an absent file", absent, admin.headers(), "absent")

	viewer := w.viewerOf(t, admin, "viewer@example.com")
	w.expect(t, "a viewer", file, viewer.headers(), "caller")

	elsewhere := admin
	elsewhere.org = must(w.org.CreateOrganization(ctx, req(admin, &pluxv1.CreateOrganizationRequest{Key: "other", Name: "Other"})))(t).GetOrganization().GetId()
	outsider := w.viewerOf(t, elsewhere, "outsider@example.com")
	w.expect(t, "a person of another organisation", file, outsider.headers(), "absent")
	outsider.org = admin.org
	w.expect(t, "a person naming an organisation they are not in", file, outsider.headers(), "absent")

	token := func(scope string) caller {
		minted := must(w.identity.CreateAccessToken(ctx, req(admin, &pluxv1.CreateAccessTokenRequest{Name: scope, Scopes: []string{scope}, TtlSeconds: 3600})))(t)
		return caller{bearer: minted.GetSecret(), org: admin.org}
	}
	reader := token("plugin.read")
	w.expect(t, "an access token that may read plugins", bundle, reader.headers(), "caller")
	w.expect(t, "an access token that may read the audit log", file, token("audit.read").headers(), "absent")

	refused := func(name string, want int, h http.Header) {
		t.Helper()
		var bodies []string
		for _, path := range []string{file, absent} {
			status, body, got := w.download(t, http.MethodGet, path, h.Clone())
			if status != want || got.Get("Cache-Control") != "private, no-store" || got.Get("DPoP-Nonce") != "" {
				t.Errorf("%s: %d %q %v, want %d", name, status, body, got, want)
			}
			bodies = append(bodies, body)
		}
		if bodies[0] != bodies[1] {
			t.Errorf("%s: a stored object is told from an absent one: %q and %q", name, bodies[0], bodies[1])
		}
	}
	forged := admin.headers()
	forged.Del(api.CSRFHeader)
	refused("a session without its CSRF token", http.StatusForbidden, forged)
	forged.Set(api.CSRFHeader, viewer.csrf)
	refused("a session with another's CSRF token", http.StatusForbidden, forged)
	both := admin.headers()
	both.Set("Authorization", "Bearer "+reader.bearer)
	refused("a session and an access token", http.StatusUnauthorized, both)
	refused("an unknown access token", http.StatusUnauthorized, header("Bearer plux_pat_unknown", ""))
	refused("a scheme the server does not know", http.StatusUnauthorized, header("Basic dXNlcjpwYXNz", ""))
	must(w.identity.Logout(ctx, req(viewer, &pluxv1.LogoutRequest{})))(t)
	refused("a session that ended", http.StatusUnauthorized, viewer.headers())
}

// viewerOf adds a person to the inviter's organisation as a viewer and signs
// them in.
func (w *world) viewerOf(t *testing.T, inviter caller, email string) caller {
	t.Helper()
	ctx := context.Background()
	added := must(w.org.AddMember(ctx, req(inviter, &pluxv1.AddMemberRequest{Email: email, Role: string(auth.RoleViewer)})))(t)
	must(w.identity.AcceptInvitation(ctx, connect.NewRequest(&pluxv1.AcceptInvitationRequest{Invitation: added.GetInvitation(), DisplayName: "Viewer", Password: "correct horse battery"})))(t)
	c := w.signIn(t, email)
	c.org = inviter.org
	return c
}

// environment returns the identifier of an app's environment.
func (w *world) environment(t *testing.T, c caller, app, key string) string {
	t.Helper()
	for _, e := range must(w.app.ListEnvironments(t.Context(), req(c, &pluxv1.ListEnvironmentsRequest{AppId: app})))(t).GetEnvironments() {
		if e.GetKey() == key {
			return e.GetId()
		}
	}
	t.Fatalf("the app has no environment %s", key)
	return ""
}

// Verifies: SRV-065, LIM-001, DEP-041.
// Only an authenticated download counts, against the device's own
// allowance; one too many is refused with the time to wait. A refused
// credential counts against its address. A public object, and a request
// without a credential, count against neither.
func TestObjectAccessAllowances(t *testing.T) {
	t.Parallel()
	w := newWorldWith(t, worldConfig{PerDevice: 3, PerAddress: 2})
	admin, app, _ := w.releasedApp(t)
	sum, _ := w.releasedFile(t, admin.org)
	public, absent := objectPath(objects.KindAsset, sum), objectPath(objects.KindAsset, make([]byte, 32))
	dev := w.registerAndroid(t, app, "1.0.0")
	dev.refresh(t)
	limited := func(who string, h http.Header) {
		t.Helper()
		status, body, got := w.download(t, http.MethodGet, absent, h)
		if status != http.StatusTooManyRequests || got.Get("Retry-After") == "" || got.Get("Cache-Control") != "private, no-store" {
			t.Errorf("%s: %d %q, headers %v, want 429 with the time to wait", who, status, body, got)
		}
	}
	for range 5 {
		w.expect(t, "a public file with a device's credentials", public, dev.signed(t, public, nil), "anyone")
		w.expect(t, "no credential", absent, nil, "absent")
	}
	for range 3 {
		w.expect(t, "a device within its allowance", absent, dev.signed(t, absent, nil), "absent")
	}
	limited("a device beyond its allowance", dev.signed(t, absent, nil))
	for range 2 {
		if status, _, _ := w.download(t, http.MethodGet, absent, header("Bearer plux_pat_unknown", "")); status != http.StatusUnauthorized {
			t.Errorf("an unknown token: %d", status)
		}
	}
	limited("an address that guesses tokens", header("Bearer plux_pat_unknown", ""))
	w.expect(t, "no credential from that address", absent, nil, "absent")
}

// objectRules answers with fixed decisions.
type objectRules struct {
	public bool
	err    error
}

func (r objectRules) PublicObject(context.Context, objects.Kind, []byte) (bool, error) {
	return r.public, r.err
}

func (r objectRules) DeviceObject(context.Context, device.Identity, objects.Kind, []byte) (bool, error) {
	return true, r.err
}

func (r objectRules) PersonObject(context.Context, auth.Principal, objects.Kind, []byte) (bool, error) {
	return true, r.err
}

// Verifies: DEP-041, SEC-053.
// When the server cannot tell who may have an object, nobody gets it: the
// answer says that the service is unavailable and nothing of the failure.
func TestObjectAccessFailsClosed(t *testing.T) {
	t.Parallel()
	access := api.ObjectAccess{Releases: objectRules{public: true, err: errors.New("the database at 10.0.0.5 is down")}}
	res := httptest.NewRecorder()
	got := access.Decide(res, httptest.NewRequestWithContext(t.Context(), http.MethodGet, "/v1/objects/assets/00/00", nil), objects.KindAsset, make([]byte, 32))
	if got != api.ObjectAnswered || res.Code != http.StatusServiceUnavailable || strings.Contains(res.Body.String(), "10.0.0.5") || res.Header().Get("Cache-Control") != "private, no-store" {
		t.Errorf("a failing lookup: audience %d, %d %q %v", got, res.Code, res.Body, res.Header())
	}
	if api.ObjectNobody != 0 {
		t.Error("the zero audience serves somebody")
	}
}
