// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync_test

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"encoding/hex"
	"encoding/json"
	"errors"
	"maps"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/runtimesync"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
	ussdrelease "github.com/nightCode42/plux3/backend/internal/ussd/release"
)

// The connections of the world, by their identifiers.
const (
	ownConnection     = "01f0c450-6c00-7000-8000-00000000c001"
	foreignConnection = "01f0c450-6c00-7000-8000-00000000c002"
	otherConnection   = "01f0c450-6c00-7000-8000-00000000c003"
	noConnection      = "01f0c450-6c00-7000-8000-00000000c00f"
)

// refusal is the one text a refused runtime reads.
const refusal = "the server runtime is not enrolled for this call"

const adapter = runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER

// calls makes one call of each RPC about an app and one of its environments.
func calls(app, environment, connection string, bundleHash []byte) map[string]func(runtimepbconnect.RuntimeSyncServiceClient) error {
	ctx := context.Background()
	return map[string]func(runtimepbconnect.RuntimeSyncServiceClient) error{
		"ListEnvironments": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.ListEnvironments(ctx, connect.NewRequest(&runtimepb.ListEnvironmentsRequest{}))
			return err
		},
		"GetManifest": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.GetManifest(ctx, connect.NewRequest(&runtimepb.GetManifestRequest{AppId: app, EnvironmentId: environment, Channel: "production"}))
			return err
		},
		"GetControl": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.GetControl(ctx, connect.NewRequest(&runtimepb.GetControlRequest{AppId: app, EnvironmentId: environment, Channel: "production"}))
			return err
		},
		"GetMetadata": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.GetMetadata(ctx, connect.NewRequest(&runtimepb.GetMetadataRequest{AppId: app, EnvironmentId: environment, Name: "1.root.json"}))
			return err
		},
		"GetBundle": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := download(c, app, environment, bundleHash)
			return err
		},
		"GetChannelKeys": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.GetChannelKeys(ctx, connect.NewRequest(&runtimepb.GetChannelKeysRequest{AppId: app}))
			return err
		},
		"GetConnectionSecrets": func(c runtimepbconnect.RuntimeSyncServiceClient) error {
			_, err := c.GetConnectionSecrets(ctx, connect.NewRequest(&runtimepb.GetConnectionSecretsRequest{Kind: adapter, ConnectionId: connection}))
			return err
		},
	}
}

// download reads a bundle and returns its chunks.
func download(c runtimepbconnect.RuntimeSyncServiceClient, app, environment string, hash []byte) ([][]byte, error) {
	s, err := c.GetBundle(context.Background(), connect.NewRequest(&runtimepb.GetBundleRequest{AppId: app, EnvironmentId: environment, Sha256: hash}))
	if err != nil {
		return nil, err
	}
	defer func() { _ = s.Close() }()
	var out [][]byte
	for s.Receive() {
		out = append(out, bytes.Clone(s.Msg().GetChunk()))
	}
	return out, s.Err()
}

func sumOf(t *testing.T, b release.SignedBundle) []byte {
	t.Helper()
	sum, err := hex.DecodeString(strings.TrimPrefix(b.Hash, "sha256:"))
	if err != nil {
		t.Fatal(err)
	}
	return sum
}

// wantRefused checks a refusal of the runtime: its code and its one text.
func wantRefused(t *testing.T, what string, err error) {
	t.Helper()
	e, ok := errors.AsType[*connect.Error](err)
	if !ok || e.Code() != connect.CodePermissionDenied || !strings.Contains(e.Message(), plxerr.ServerRuntimeRefused.String()) || !strings.Contains(e.Message(), refusal) {
		t.Errorf("%s: %v, want PLX-6309", what, err)
	}
}

// wantNotFound checks that something does not exist, which is no refusal of
// the runtime.
func wantNotFound(t *testing.T, what string, err error) {
	t.Helper()
	if connect.CodeOf(err) != connect.CodeNotFound || strings.Contains(err.Error(), plxerr.ServerRuntimeRefused.String()) {
		t.Errorf("%s: %v, want not found", what, err)
	}
}

// Verifies: USSD-033, USSD-034, SEC-053, SEC-043.
// Every call of the service is refused, with one text, unless the connection
// carries the certificate the runtime is enrolled with and the call an unused
// proof of its own for this very procedure. A connection without a
// certificate of the internal authority does not come about.
func TestEveryCallIsAuthenticated_SEC_053(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.released(t)
	w.ceremony(t, "production")
	w.connections[ownConnection] = connection{organization: w.Org, version: 1}
	one, two := w.enrol(t, "one"), w.enrol(t, "two")
	stale := map[string]string{}
	every := calls(w.App, w.Envs["production"], ownConnection, sumOf(t, w.manifest(t, "production").AppBundle))

	good := one.client(t, one.http, w.url, nil)
	replay := one.client(t, one.http, w.url, func(h http.Header) { stale["proof"] = h.Get(runtimeproof.Header) })
	otherProcedure, err := one.Proof(context.Background(), "/plux.internal.runtime.v1.RuntimeSyncService/Another")
	if err != nil {
		t.Fatal(err)
	}
	replacing := func(proof func() string) credentials {
		return func(h http.Header) { h.Set(runtimeproof.Header, proof()) }
	}
	for name, call := range every {
		if err := call(good); connect.CodeOf(err) == connect.CodePermissionDenied || err != nil && name != "GetControl" {
			t.Errorf("%s of an enrolled runtime: %v", name, err)
		}
		if err := call(replay); connect.CodeOf(err) == connect.CodePermissionDenied {
			t.Errorf("%s: %v", name, err)
		}
		for what, c := range map[string]runtimepbconnect.RuntimeSyncServiceClient{
			"another workload's certificate": one.client(t, two.http, w.url, nil),
			"another runtime's name":         one.client(t, one.http, w.url, func(h http.Header) { h.Set(runtimeproof.HeaderRuntimeID, two.id) }),
			"no name":                        one.client(t, one.http, w.url, func(h http.Header) { h.Del(runtimeproof.HeaderRuntimeID) }),
			"no proof":                       one.client(t, one.http, w.url, func(h http.Header) { h.Del(runtimeproof.Header) }),
			"a proof that was used":          one.client(t, one.http, w.url, replacing(func() string { return stale["proof"] })),
			"a proof for another procedure":  one.client(t, one.http, w.url, replacing(func() string { return otherProcedure })),
		} {
			wantRefused(t, name+" with "+what, call(c))
		}
	}

	// Without a certificate there is no connection; and where a listener
	// does not ask for one, the handler refuses.
	roots := one.http.Transport.(*http.Transport).TLSClientConfig.RootCAs
	bare := &http.Client{Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: roots, MinVersion: tls.VersionTLS13}}}
	t.Cleanup(bare.CloseIdleConnections)
	if err := every["ListEnvironments"](one.client(t, bare, w.url, nil)); err == nil || strings.Contains(err.Error(), plxerr.ServerRuntimeRefused.String()) {
		t.Errorf("without a certificate: %v, want no connection", err)
	}
	_, files := w.authority.issue(t, "api")
	config, err := httpx.InternalServerTLS(files)
	if err != nil {
		t.Fatal(err)
	}
	config.ClientAuth = tls.RequestClientCert
	lax := w.serve(t, config)
	for name, call := range every {
		wantRefused(t, name+" without a certificate", call(one.client(t, bare, lax, nil)))
	}

	// A runtime in this process is authenticated like any other.
	local := func(d *deployment) *http.Client {
		return &http.Client{Transport: handlerTransport{w.handler.InProcess(d.cert)}}
	}
	for name, call := range every {
		if err := call(one.client(t, local(one), "http://api", nil)); connect.CodeOf(err) == connect.CodePermissionDenied {
			t.Errorf("%s in the process: %v", name, err)
		}
		wantRefused(t, name+" in the process with another certificate", call(one.client(t, local(two), "http://api", nil)))
		wantRefused(t, name+" in the process without a proof", call(one.client(t, local(one), "http://api", func(h http.Header) { h.Del(runtimeproof.Header) })))
	}

	if _, err := w.runtimes.Revoke(context.Background(), w.Owner, one.id, "lost"); err != nil {
		t.Fatal(err)
	}
	for name, call := range every {
		wantRefused(t, name+" of a revoked runtime", call(good))
		if err := call(two.client(t, two.http, w.url, nil)); connect.CodeOf(err) == connect.CodePermissionDenied {
			t.Errorf("%s of the other runtime: %v", name, err)
		}
	}
}

// Verifies: USSD-033, USSD-034, USSD-032.
// A runtime gets nothing of an app outside its scopes, nor of an environment
// that asks for keys in a store it does not have. What does not exist is
// "not found": that is not a refusal of the runtime, which would drop all it
// holds.
func TestScopeOfEveryCall_USSD_033(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	w.released(t)
	second, err := w.Tenancy.CreateApp(ctx, w.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	w.connections[ownConnection] = connection{organization: w.Org, version: 1}
	w.connections[foreignConnection] = connection{organization: w.NewID(t), version: 1}
	w.connections[otherConnection] = connection{organization: w.Org, app: second.ID, version: 1}
	hash := sumOf(t, w.manifest(t, "production").AppBundle)
	d := w.enrol(t, "one", runtimes.Scope{OrganizationID: w.Org, AppID: second.ID})
	c := d.client(t, d.http, w.url, nil)
	for name, call := range calls(w.App, w.Envs["production"], foreignConnection, hash) {
		if name != "ListEnvironments" {
			wantRefused(t, name+" of an app out of scope", call(c))
		}
	}
	// The environment is one of the app out of scope.
	for name, call := range calls(second.ID, w.Envs["production"], ownConnection, hash) {
		switch err := call(c); name {
		case "ListEnvironments", "GetChannelKeys", "GetConnectionSecrets":
			if err != nil {
				t.Errorf("%s: %v", name, err)
			}
		default:
			if err == nil {
				t.Errorf("%s answers for the environment of another app", name)
			}
		}
	}

	serves := w.enrol(t, "two")
	c = serves.client(t, serves.http, w.url, nil)
	production := w.Envs["production"]
	secrets := func(kind runtimepb.ConnectionKind, id string) error {
		_, err := c.GetConnectionSecrets(ctx, connect.NewRequest(&runtimepb.GetConnectionSecretsRequest{Kind: kind, ConnectionId: id}))
		return err
	}
	wantRefused(t, "a connection of another app", secrets(adapter, otherConnection))
	wantNotFound(t, "no such connection", secrets(adapter, noConnection))
	wantNotFound(t, "a kind that is not served", secrets(runtimepb.ConnectionKind_CONNECTION_KIND_UNSPECIFIED, ownConnection))
	_, err = download(c, w.App, production, make([]byte, sha256.Size))
	wantNotFound(t, "no such bundle", err)
	_, err = c.GetManifest(ctx, connect.NewRequest(&runtimepb.GetManifestRequest{AppId: w.App, EnvironmentId: production, Channel: "nowhere"}))
	wantNotFound(t, "no such channel", err)
	_, err = c.GetControl(ctx, connect.NewRequest(&runtimepb.GetControlRequest{AppId: w.App, EnvironmentId: w.Envs["development"], Channel: "nowhere"}))
	wantNotFound(t, "no control document", err)

	// One environment of the app now asks for keys in hardware.
	if _, err := w.configs.Set(ctx, w.Owner, seccfg.Change{AppID: w.App, EnvironmentID: production, Profile: "standard", Overrides: []byte(`{"runtimeKeyBackend":"pkcs11"}`)}); err != nil {
		t.Fatal(err)
	}
	w.connections[ownConnection] = connection{organization: w.Org, app: w.App, version: 1}
	for name, call := range calls(w.App, production, ownConnection, hash) {
		if name != "ListEnvironments" {
			wantRefused(t, name+" with keys in the wrong store", call(c))
		}
	}
	list, err := c.ListEnvironments(ctx, connect.NewRequest(&runtimepb.ListEnvironmentsRequest{}))
	if err != nil || len(list.Msg.GetEnvironments()) != 0 {
		t.Errorf("the app is still listed: %v, %v", list, err)
	}
}

// Verifies: USSD-034, SEC-056.
// A runtime lists its environments and reads the manifest, the control
// document, the update metadata with the kind of every key, and the bundles
// of one, in chunks; not those only another environment names.
func TestServesReleases_USSD_034(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	w.released(t)
	w.ceremony(t, "production")
	production := w.Envs["production"]
	d := w.enrol(t, "one", runtimes.Scope{OrganizationID: w.Org}, runtimes.Scope{OrganizationID: w.Org, AppID: w.App})
	c := d.client(t, d.http, w.url, nil)

	list, err := c.ListEnvironments(ctx, connect.NewRequest(&runtimepb.ListEnvironmentsRequest{}))
	if err != nil {
		t.Fatal(err)
	}
	listed := map[string]string{}
	for _, e := range list.Msg.GetEnvironments() {
		listed[e.GetKey()] = e.GetEnvironmentId()
		if e.GetOrganizationId() != w.Org || e.GetAppId() != w.App || e.GetProduction() != (e.GetKey() == "production") {
			t.Errorf("listed %v", e)
		}
	}
	if !maps.Equal(listed, w.Envs) || len(list.Msg.GetEnvironments()) != len(w.Envs) {
		t.Errorf("listed %v, want %v, each once", listed, w.Envs)
	}

	device, err := w.releases.GetManifest(ctx, release.ManifestRequest{OrganizationID: w.Org, AppID: w.App, EnvironmentID: production, DeviceID: w.NewID(t)})
	if err != nil {
		t.Fatal(err)
	}
	ask := func(channel string, held ...string) *runtimepb.GetManifestResponse {
		t.Helper()
		res, err := c.GetManifest(ctx, connect.NewRequest(&runtimepb.GetManifestRequest{AppId: w.App, EnvironmentId: production, Channel: channel, Held: held}))
		if err != nil {
			t.Fatal(err)
		}
		return res.Msg
	}
	m := ask("production")
	if m.GetEtag() != device.ETag || !bytes.Equal(m.GetManifest().GetSigned(), device.Signed) || len(m.GetManifest().GetSignatures()) != len(device.Signatures) || m.GetContentKey() != nil || m.GetVaries() {
		t.Errorf("the manifest is not the device's: %v", m)
	}
	if held := ask("production", m.GetEtag()); held.GetManifest() != nil || held.GetEtag() != m.GetEtag() || held.GetNoRelease() {
		t.Errorf("a held manifest: %v", held)
	}

	metadata := func(name string) *runtimepb.GetMetadataResponse {
		t.Helper()
		res, err := c.GetMetadata(ctx, connect.NewRequest(&runtimepb.GetMetadataRequest{AppId: w.App, EnvironmentId: production, Name: name}))
		if err != nil {
			t.Fatal(err)
		}
		return res.Msg
	}
	root := metadata("1.root.json")
	parsed, err := updatemeta.ParseDocument(root.GetDocument())
	if err != nil {
		t.Fatal(err)
	}
	var keys updatemeta.Root
	if err := json.Unmarshal(parsed.Signed, &keys); err != nil {
		t.Fatal(err)
	}
	for id := range keys.Keys {
		if root.GetKeyEnvironments()[id] != updatemeta.EnvProduction {
			t.Errorf("the key %s is marked %q", id, root.GetKeyEnvironments()[id])
		}
	}
	if next := metadata("2.root.json"); !next.GetMissing() || next.GetDocument() != nil || len(next.GetKeyEnvironments()) == 0 {
		t.Errorf("a root that does not exist yet: %v", next)
	}
	if stamp := metadata("timestamp.json"); stamp.GetMissing() || len(stamp.GetDocument()) == 0 || len(stamp.GetKeyEnvironments()) != 0 {
		t.Errorf("the timestamp: %v", stamp)
	}

	if _, err := w.releases.SetControl(ctx, w.Owner, release.Control{AppID: w.App, EnvironmentID: production, Message: "back soon"}); err != nil {
		t.Fatal(err)
	}
	w.run(t)
	control := func(etag string) *runtimepb.GetControlResponse {
		t.Helper()
		res, err := c.GetControl(ctx, connect.NewRequest(&runtimepb.GetControlRequest{AppId: w.App, EnvironmentId: production, Channel: "production", IfNoneMatch: etag}))
		if err != nil {
			t.Fatal(err)
		}
		return res.Msg
	}
	public, err := w.releases.GetControlDocument(ctx, release.ControlRequest{OrganizationID: w.Org, EnvironmentID: production, Channel: "production"})
	if err != nil {
		t.Fatal(err)
	}
	doc := control("")
	if len(public.Signed) == 0 || !bytes.Equal(doc.GetSigned(), public.Signed) || doc.GetEtag() != public.ETag || doc.GetNotModified() {
		t.Errorf("the control document %s is not the public one %s", doc.GetEtag(), public.ETag)
	}
	if again := control(doc.GetEtag()); !again.GetNotModified() || again.GetSigned() != nil {
		t.Errorf("an unchanged control document: %v", again)
	}

	signed := w.manifest(t, "production")
	for _, b := range append([]release.SignedBundle{signed.AppBundle}, signed.Plugins[0].SignedBundle) {
		chunks, err := download(c, w.App, production, sumOf(t, b))
		if err != nil {
			t.Fatal(err)
		}
		if data := bytes.Join(chunks, nil); int64(len(data)) > b.Size {
			t.Errorf("a bundle of %d bytes, and its manifest says %d", len(data), b.Size)
		}
		for i, chunk := range chunks {
			if len(chunk) > 256<<10 || i < len(chunks)-1 && len(chunk) != 256<<10 {
				t.Errorf("chunk %d of %d has %d bytes", i, len(chunks), len(chunk))
			}
		}
	}
	// The other environments, which nothing was promoted to, name none of them.
	for name, id := range w.Envs {
		if id != production {
			_, err := download(c, w.App, id, sumOf(t, signed.AppBundle))
			wantNotFound(t, "a bundle in "+name, err)
		}
	}
}

// Verifies: USSD-033, SEC-053.
// Channel keys and the secrets of a connection open with the keys of the
// runtime that asked, bound to what they are for, and with nobody else's.
// Every delivery of secrets is in the audit log; no secret is.
func TestServesKeysAndSecrets_USSD_033(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	secret := map[string]string{"password": "opensesame"}
	w.connections[ownConnection] = connection{organization: w.Org, secrets: secret, version: 7}
	w.connections[otherConnection] = connection{organization: w.Org, version: 1}
	d, stranger := w.enrol(t, "one"), w.enrol(t, "two")
	c := d.client(t, d.http, w.url, nil)

	first, err := c.GetChannelKeys(ctx, connect.NewRequest(&runtimepb.GetChannelKeysRequest{AppId: w.App}))
	if err != nil || len(first.Msg.GetKeys()) != 1 {
		t.Fatalf("channel keys: %v, %v", first, err)
	}
	if _, err := w.runtimes.RotateChannelKey(ctx, w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	reader, err := ussdrelease.NewClient(ussdrelease.ClientOptions{HTTP: d.http, BaseURL: w.url, RuntimeID: d.id, Prover: d, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	keys, err := ussdrelease.NewChannelKeys(reader, signing.RuntimeOnly(d.keys))
	if err != nil {
		t.Fatal(err)
	}
	if key, id, err := keys.SessionKey(ctx, w.Org, w.App); err != nil || id == first.Msg.GetKeys()[0].GetId() || len(key) == 0 {
		t.Errorf("the current key after a rotation is %q: %v", id, err)
	}

	res, err := c.GetConnectionSecrets(ctx, connect.NewRequest(&runtimepb.GetConnectionSecretsRequest{Kind: adapter, ConnectionId: ownConnection}))
	if err != nil {
		t.Fatal(err)
	}
	open := func(by *deployment, info, data []byte) (map[string]string, error) {
		wrapped := bundle.WrappedKey{EphemeralPublicKey: res.Msg.GetKey().GetEphemeralPublicKey(), Wrapped: res.Msg.GetKey().GetWrapped()}
		peer, err := ecdh.P256().NewPublicKey(wrapped.EphemeralPublicKey)
		if err != nil {
			return nil, err
		}
		public, err := by.keys.PublicKeys(ctx)
		if err != nil {
			return nil, err
		}
		shared, err := by.keys.Agree(ctx, peer)
		if err != nil {
			return nil, err
		}
		key, err := bundle.UnwrapWithSecret(wrapped, public.Agreement, shared, info)
		if err != nil {
			return nil, err
		}
		block, err := aes.NewCipher(key)
		if err != nil {
			return nil, err
		}
		aead, err := cipher.NewGCM(block)
		if err != nil {
			return nil, err
		}
		plain, err := aead.Open(nil, res.Msg.GetNonce(), res.Msg.GetCiphertext(), data)
		if err != nil {
			return nil, err
		}
		var out map[string]string
		return out, json.Unmarshal(plain, &out)
	}
	info, data := bundle.ConnectionKeyInfo(d.id, ownConnection), bundle.ConnectionData(ownConnection, 7)
	if got, err := open(d, info, data); err != nil || !maps.Equal(got, secret) || res.Msg.GetVersion() != 7 {
		t.Errorf("the secrets of version %d do not open: %v", res.Msg.GetVersion(), err)
	}
	for name, try := range map[string]func() (map[string]string, error){
		"another runtime": func() (map[string]string, error) { return open(stranger, info, data) },
		"for another connection": func() (map[string]string, error) {
			return open(d, bundle.ConnectionKeyInfo(d.id, otherConnection), data)
		},
		"as another version": func() (map[string]string, error) { return open(d, info, bundle.ConnectionData(ownConnection, 8)) },
	} {
		if _, err := try(); err == nil {
			t.Errorf("the secrets open %s", name)
		}
	}
	// A connection without secrets answers with none, and is audited too.
	if got, version, err := keys.ConnectionSecrets(ctx, adapter, otherConnection); err != nil || version != 1 || len(got) != 0 {
		t.Errorf("a connection without secrets: version %d with %d, %v", version, len(got), err)
	}
	entries := w.Audit(t, audit.ConnectionSecretsDelivered)
	want := []string{ownConnection, otherConnection}
	if got := []string{entries[0].TargetID, entries[len(entries)-1].TargetID}; len(entries) != 2 || !slices.Equal(got, want) || strings.Contains(entries[0].Detail, secret["password"]) {
		t.Errorf("%d deliveries are audited, of %v", len(entries), got)
	}
}

// Verifies: USSD-033, USSD-034, SEC-053, SEC-056.
// From end to end over mutual TLS: a deployment is enrolled, lists what it
// serves, and fetches, verifies and opens a confidential release that was
// published for it. Revoked, it drops the release and every key.
func TestReleasesEndToEnd_USSD_034(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	production := w.Envs["production"]
	if _, err := w.configs.Set(ctx, w.Owner, seccfg.Change{AppID: w.App, EnvironmentID: production, Profile: "standard", Overrides: []byte(`{"confidentialBundles":"required"}`)}); err != nil {
		t.Fatal(err)
	}
	published := w.released(t)
	w.ceremony(t, "production")
	d := w.enrol(t, "one")
	client, err := ussdrelease.NewClient(ussdrelease.ClientOptions{HTTP: d.http, BaseURL: w.url, RuntimeID: d.id, Prover: d, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	revoked := 0
	releases, err := ussdrelease.New(ussdrelease.Options{
		Client: client, Keys: signing.RuntimeOnly(d.keys), Now: w.Clock, OnRevoked: func() { revoked++ },
	})
	if err != nil {
		t.Fatal(err)
	}
	keys, err := ussdrelease.NewChannelKeys(client, signing.RuntimeOnly(d.keys))
	if err != nil {
		t.Fatal(err)
	}
	ref := ussdrelease.Ref{Organization: w.Org, App: w.App, Environment: production, Channel: "production"}
	person := make([]byte, sha256.Size)
	if _, err := rand.Read(person); err != nil {
		t.Fatal(err)
	}
	caller := ussdrelease.Caller{UserHash: hex.EncodeToString(person), Locale: "en"}
	got, err := releases.For(ctx, ref, caller)
	if err != nil {
		t.Fatal(err)
	}
	if got.Release == nil || got.Sequence != published.Sequence {
		t.Errorf("the runtime serves release %d, want %d", got.Sequence, published.Sequence)
	}
	if n := len(w.Audit(t, audit.RuntimeContentKeyDelivered)); n != 1 {
		t.Errorf("%d deliveries of the content key are audited, want one", n)
	}
	if _, _, err := keys.SessionKey(ctx, w.Org, w.App); err != nil {
		t.Errorf("the channel key: %v", err)
	}

	if _, err := w.runtimes.Revoke(ctx, w.Owner, d.id, "lost"); err != nil {
		t.Fatal(err)
	}
	w.Now = w.Now.Add(time.Minute)
	if _, err := releases.For(ctx, ref, caller); err == nil {
		t.Error("a revoked runtime still serves the release")
	}
	if _, err := releases.Pinned(ctx, ref, got.Sequence); err == nil {
		t.Error("a revoked runtime still serves the sessions of the release")
	}
	if _, _, err := keys.SessionKey(ctx, w.Org, w.App); err == nil {
		t.Error("a revoked runtime still has the channel key")
	}
	if revoked != 1 {
		t.Errorf("told of the revocation %d times, want once", revoked)
	}
}

// Verifies: LIM-002, USSD-034.
// Each environment comes with the limits its organisation or its app has
// lowered, and with no other. Nothing of a neighbouring app is among them.
func TestLimitsOfTheApps_LIM_002(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	second, err := w.Tenancy.CreateApp(ctx, w.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	d := w.enrol(t, "one", runtimes.Scope{OrganizationID: w.Org})
	c := d.client(t, d.http, w.url, nil)
	check := func(when string, want map[string]map[string]int64) {
		t.Helper()
		res, err := c.ListEnvironments(ctx, connect.NewRequest(&runtimepb.ListEnvironmentsRequest{}))
		if err != nil {
			t.Fatal(err)
		}
		seen := map[string]bool{}
		for _, e := range res.Msg.GetEnvironments() {
			seen[e.GetAppId()] = true
			if !maps.Equal(e.GetLimits(), want[e.GetAppId()]) {
				t.Errorf("%s: %s of app %s comes with %v, want %v", when, e.GetKey(), e.GetAppId(), e.GetLimits(), want[e.GetAppId()])
			}
		}
		if !seen[w.App] || !seen[second.ID] {
			t.Fatalf("%s: the environments of an app are missing", when)
		}
	}
	check("nothing is lowered", nil)
	if _, err := w.Tenancy.SetAppLimit(ctx, w.Owner, w.App, "ussd.screensPerSession", 5); err != nil {
		t.Fatal(err)
	}
	check("one app has a limit", map[string]map[string]int64{w.App: {"ussd.screensPerSession": 5}})
	if _, err := w.Tenancy.SetOrganizationLimit(ctx, w.Owner, "ussd.sessionsPerNumberPerHour", 7); err != nil {
		t.Fatal(err)
	}
	check("the organisation has one too", map[string]map[string]int64{
		w.App: {"ussd.screensPerSession": 5, "ussd.sessionsPerNumberPerHour": 7}, second.ID: {"ussd.sessionsPerNumberPerHour": 7},
	})
}

// Verifies: USSD-033.
func TestNew_USSD_033(t *testing.T) {
	t.Parallel()
	if _, err := runtimesync.New(runtimesync.Options{}); err == nil {
		t.Error("a handler without the registry of runtimes")
	}
}

// handlerTransport hands requests to a handler of this process.
type handlerTransport struct{ handler http.Handler }

func (h handlerTransport) RoundTrip(r *http.Request) (*http.Response, error) {
	w := httptest.NewRecorder()
	h.handler.ServeHTTP(w, r)
	return w.Result(), nil
}
