// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package inapp_test

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"errors"
	"slices"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/push"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
)

const (
	hana  = "person-hana"
	dawit = "person-dawit"

	summary = `{"amount":"100.00","currency":"ETB","payee":"1000200030"}`
)

// world is an app that is served on a text channel, with its approvals.
type world struct {
	*governancetest.World
	t    *testing.T
	svc  *inapp.Service
	env  string
	keys map[string]*ecdsa.PrivateKey // by device
	sent [][]string                   // the devices of each notification
}

// SCAKey is the key a device enrolled.
func (w *world) SCAKey(_ context.Context, d device.Identity) (device.SCAKey, error) {
	key := w.keys[d.DeviceID]
	if key == nil {
		return device.SCAKey{}, plxerr.New(plxerr.ResourceNotFound, "the device has no SCA key")
	}
	return device.SCAKey{Public: &key.PublicKey}, nil
}

// Verify accepts the token tokenOf makes.
func (w *world) Verify(_ context.Context, token string, b gateway.BoundTo) (gateway.User, error) {
	for _, person := range []string{hana, dawit} {
		if token == tokenOf(b.DeviceID, person) && b.Upstream == gateway.ApprovalAudience && b.AppID == w.App && b.EnvironmentID == w.env {
			return gateway.User{Subject: person}, nil
		}
	}
	return gateway.User{}, plxerr.New(plxerr.UserTokenInvalid, "user token failed check")
}

func tokenOf(deviceID, person string) string { return deviceID + "/" + person }

// NotifyApproval remembers whom it was asked to notify.
func (w *world) NotifyApproval(_ context.Context, tx pgx.Tx, job push.ApprovalJob) error {
	if tx == nil || job.OrganizationID != w.Org || job.AppID != w.App || job.EnvironmentID != w.env || !job.Until.Equal(w.Now.Add(5*time.Minute)) {
		return errors.New("a notification for another app or another time")
	}
	w.sent = append(w.sent, slices.Clone(job.DeviceIDs))
	return nil
}

func newWorld(t *testing.T) *world {
	t.Helper()
	w := &world{World: governancetest.New(t), t: t, keys: map[string]*ecdsa.PrivateKey{}}
	w.env = w.Envs["production"]
	w.channelKey()
	var err error
	if w.svc, err = inapp.New(w.options()); err != nil {
		t.Fatal(err)
	}
	return w
}

func (w *world) options() inapp.Options {
	return inapp.Options{
		DB: w.DB, Crypter: w.Signer, Audit: w.Log, IDs: w.Gen, Keys: w, Users: w, Notifier: w, Now: w.Clock,
		Production: func(context.Context, string) (bool, error) { return true, nil },
		Limits:     func(context.Context, pgx.Tx, string, string) (limits.Set, error) { return limits.Defaults(), nil },
	}
}

// channelKey gives the app a text-channel key, as serving it does.
func (w *world) channelKey() {
	w.t.Helper()
	configs, err := seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log, Now: w.Clock})
	if err != nil {
		w.t.Fatal(err)
	}
	svc, err := runtimes.New(runtimes.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: limits.Defaults(), Crypter: w.Signer, Settings: configs, Now: w.Clock,
	})
	if err != nil {
		w.t.Fatal(err)
	}
	if _, err := svc.RotateChannelKey(w.t.Context(), w.Owner, w.App); err != nil {
		w.t.Fatal(err)
	}
}

func (w *world) exec(sql string, args ...any) {
	w.t.Helper()
	if err := w.Tx(w.t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
}

func (w *world) count(sql string, args ...any) int {
	w.t.Helper()
	var n int
	if err := w.Tx(w.t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql, args...).Scan(&n) //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	return n
}

// device registers a device at a level with an SCA key.
func (w *world) device(level string) device.Identity {
	w.t.Helper()
	id := w.NewID(w.t)
	w.exec(`INSERT INTO devices (id, organization_id, app_id, environment_id, platform, secret_hash, assurance_level) VALUES ($1, $2, $3, $4, 'android', '\x00', $5)`,
		id, w.Org, w.App, w.env, level)
	w.exec(`INSERT INTO device_sca_keys (device_id, organization_id, public_key, jkt, key_storage, attestation_provider) VALUES ($1, $2, '\x04', 'jkt', 'strongbox', 'key_attestation')`,
		id, w.Org)
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		w.t.Fatal(err)
	}
	w.keys[id] = key
	return device.Identity{DeviceID: id, OrganizationID: w.Org, AppID: w.App, EnvironmentID: w.env, Assurance: level}
}

// signedIn is a device at AL2 on which a person is signed in.
func (w *world) signedIn(person string) device.Identity {
	w.t.Helper()
	d := w.device("AL2")
	w.signIn(d, person)
	return d
}

func (w *world) signIn(d device.Identity, person string) {
	w.t.Helper()
	if err := w.svc.SignedIn(w.t.Context(), d, person, w.Now.Add(10*time.Minute)); err != nil {
		w.t.Fatalf("sign in: %v", err)
	}
}

func (w *world) action(edit func(*inapp.Action)) inapp.Action {
	a := inapp.Action{
		OrganizationID: w.Org, AppID: w.App, EnvironmentID: w.env, Runtime: "rt-1",
		Person: hana, DataSource: "core", Operation: "transfer", Summary: []byte(summary),
	}
	if edit != nil {
		edit(&a)
	}
	return a
}

// ask has the channel ask, and says what it was told.
func (w *world) ask(edit func(*inapp.Action)) bool {
	w.t.Helper()
	ok, err := w.svc.Approved(w.t.Context(), w.action(edit))
	if err != nil {
		w.t.Fatalf("ask: %v", err)
	}
	return ok
}

// waiting returns what the device of a person is shown.
func (w *world) waiting(d device.Identity, person string) inapp.Waiting {
	w.t.Helper()
	out, err := w.svc.Open(w.t.Context(), d, tokenOf(d.DeviceID, person))
	if err != nil {
		w.t.Fatalf("open: %v", err)
	}
	return out
}

func (w *world) sign(d device.Identity, challenge, shown []byte) []byte {
	w.t.Helper()
	sum := sha256.Sum256(gateway.SigningInput(challenge, shown))
	r, s, err := ecdsa.Sign(rand.Reader, w.keys[d.DeviceID], sum[:])
	if err != nil {
		w.t.Fatal(err)
	}
	return append(r.FillBytes(make([]byte, 32)), s.FillBytes(make([]byte, 32))...)
}

// approve has Hana approve what their device shows.
func (w *world) approve(d device.Identity) {
	w.t.Helper()
	r := w.waiting(d, hana).Request
	if r == nil {
		w.t.Fatal("nothing waits")
	}
	if err := w.svc.Answer(w.t.Context(), d, tokenOf(d.DeviceID, hana), r.ID, true, w.sign(d, r.Challenge, r.Summary)); err != nil {
		w.t.Fatalf("approve: %v", err)
	}
}

func wantCode(t *testing.T, what string, err error, want plxerr.Code) {
	t.Helper()
	if code, _ := plxerr.CodeOf(err); code != want {
		t.Errorf("%s: %v, want %v", what, err, want)
	}
}

func (w *world) move(d time.Duration) { w.Now = w.Now.Add(d) }
