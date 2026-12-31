// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package device_test

import (
	"context"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/attest/appattest"
	"github.com/nightCode42/plux3/backend/internal/attest/binding"
	"github.com/nightCode42/plux3/backend/internal/attest/keyattest"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/device/devicetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

var requestLeaf = []byte{0xa3}

func identityOf(r *rig, d device.Device) device.Identity {
	return device.Identity{DeviceID: d.ID, OrganizationID: r.org, AppID: d.AppID, EnvironmentID: d.EnvironmentID}
}

// provenKeys returns what an assertion would name of a device's keys, by
// use.
func provenKeys(t *testing.T, r *rig, d device.Device) map[string]device.ProvenKey {
	t.Helper()
	keys, err := r.svc.ProvenKeys(context.Background(), identityOf(r, d))
	if err != nil {
		t.Fatalf("ProvenKeys: %v", err)
	}
	out := map[string]device.ProvenKey{}
	for _, k := range keys {
		out[k.Use] = k
	}
	return out
}

// Verifies: SEC-037.
// An Android device registers its request key with a chain of its own; the
// binding covers its thumbprint, and both keys are named as proven.
func TestRegisterAndroidProvesTheRequestKey(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	k := newAndroidKeys(t, r)
	key, jwk := devicetest.NewKey(t)
	jkt := thumbprint(t, &key.PublicKey)
	r.androidKey(requestLeaf, &key.PublicKey, keyattest.SecurityTrustedEnvironment)

	challenge := r.challenge(t, "production")
	reg := k.registration(r, challenge)
	reg.RequestKeyJWK, reg.RequestKeyChain = jwk, [][]byte{requestLeaf, {2}}
	d, err := r.svc.RegisterAttested(context.Background(), reg)
	if err != nil {
		t.Fatalf("RegisterAttested: %v", err)
	}
	if want := binding.RequestHash(challenge, k.dpopJKT, k.kaJKT, k.scaJKT, jkt); r.play.Expect.RequestHash != want {
		t.Error("the binding does not cover the request key")
	}
	got := provenKeys(t, r, d)
	if want := (device.ProvenKey{Use: device.KeyUseRequest, JKT: jkt, Proven: true}); got[device.KeyUseRequest] != want {
		t.Errorf("request key = %+v, want %+v", got[device.KeyUseRequest], want)
	}
	if want := (device.ProvenKey{Use: device.KeyUseConfirmation, JKT: k.scaJKT, Proven: true}); got[device.KeyUseConfirmation] != want {
		t.Errorf("confirmation key = %+v, want %+v", got[device.KeyUseConfirmation], want)
	}

	// A re-attestation is bound to the same set of keys.
	fresh := r.challenge(t, "production")
	if _, err := r.svc.Reattest(context.Background(), d.ID, fresh, androidEvidence()); err != nil {
		t.Fatalf("Reattest: %v", err)
	}
	if want := binding.RequestHash(fresh, k.dpopJKT, k.kaJKT, k.scaJKT, jkt); r.play.Expect.RequestHash != want {
		t.Error("the re-attestation does not cover the request key")
	}
}

// Verifies: SEC-037.
func TestRegisterRefusesAnUnprovenRequestKey(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	for name, c := range map[string]struct {
		mutate func(t *testing.T, reg *device.AttestedRegistration)
		want   plxerr.Code
	}{
		"a software key": {func(t *testing.T, reg *device.AttestedRegistration) {
			t.Helper()
			key, jwk := devicetest.NewKey(t)
			r.androidKey(requestLeaf, &key.PublicKey, keyattest.SecuritySoftware)
			reg.RequestKeyJWK = jwk
		}, plxerr.KeyNotHardwareBacked},
		"no chain": {func(_ *testing.T, reg *device.AttestedRegistration) { reg.RequestKeyChain = nil }, plxerr.AttestationFailed},
		"the chain of another key": {func(t *testing.T, reg *device.AttestedRegistration) {
			t.Helper()
			_, reg.RequestKeyJWK = devicetest.NewKey(t)
		}, plxerr.AttestationFailed},
		"a chain without a key": {func(_ *testing.T, reg *device.AttestedRegistration) { reg.RequestKeyJWK = nil }, plxerr.AttestationFailed},
	} {
		k := newAndroidKeys(t, r)
		key, jwk := devicetest.NewKey(t)
		r.androidKey(requestLeaf, &key.PublicKey, keyattest.SecurityTrustedEnvironment)
		reg := k.registration(r, r.challenge(t, "production")) //nolint:contextcheck // the rig's helpers use their own background context.
		reg.RequestKeyJWK, reg.RequestKeyChain = jwk, [][]byte{requestLeaf, {2}}
		c.mutate(t, &reg)
		if _, err := r.svc.RegisterAttested(context.Background(), reg); code(err) != c.want {
			t.Errorf("%s: %v, want %v", name, err, c.want)
		}
	}
}

// Verifies: SEC-037.
// An iOS device that has its request key later proves it with an assertion
// over the binding of all its keys.
func TestIOSEnrolsTheRequestKeyByAssertion(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	r := newRig(t)
	appKey, _ := devicetest.NewKey(t)
	r.apple.Attestation = appattest.Attestation{PublicKey: &appKey.PublicKey, Receipt: []byte("receipt")}
	dpopKey, dpopJWK := devicetest.NewKey(t)
	d, err := r.svc.RegisterAttested(ctx, device.AttestedRegistration{
		AppID: r.app, Environment: "production", Platform: "ios", OSVersion: "18", RuntimeVersion: "1.0.0", Build: "42",
		Challenge: r.challenge(t, "production"), DPoPKeyJWK: dpopJWK, KeyStorage: device.KeyStorageSecureEnclave, Evidence: iosEvidence(), //nolint:contextcheck // the rig's helpers use their own background context.
	})
	if err != nil {
		t.Fatalf("RegisterAttested: %v", err)
	}
	if got := provenKeys(t, r, d); len(got) != 0 { //nolint:contextcheck // as above
		t.Errorf("a device without such keys has %+v", got)
	}
	key, jwk := devicetest.NewKey(t)
	jkt := thumbprint(t, &key.PublicKey)
	r.assert.Counter = 1
	enrol := device.RequestKeyEnrolment{
		Challenge: r.challenge(t, "production"), KeyJWK: jwk, //nolint:contextcheck // as above
		Evidence: device.Evidence{IOS: &device.IOSEvidence{Assertion: []byte("assertion")}},
	}
	got, err := r.svc.EnrolRequestKey(ctx, identityOf(r, d), enrol)
	if err != nil || got.JKT != jkt || !got.Proven() {
		t.Fatalf("EnrolRequestKey = %+v, %v", got, err)
	}
	if want := binding.Hash(enrol.Challenge, thumbprint(t, &dpopKey.PublicKey), "", "", jkt); r.assert.ClientDataHash != want {
		t.Error("the assertion is not over the binding of the request key")
	}
	if got := provenKeys(t, r, d)[device.KeyUseRequest]; got.JKT != jkt || !got.Proven { //nolint:contextcheck // as above
		t.Errorf("request key = %+v", got)
	}
	// The same challenge, and an assertion that does not advance the
	// counter, are refused.
	if _, err := r.svc.EnrolRequestKey(ctx, identityOf(r, d), enrol); err == nil {
		t.Error("a challenge served twice")
	}
	enrol.Challenge = r.challenge(t, "production") //nolint:contextcheck // as above
	if _, err := r.svc.EnrolRequestKey(ctx, identityOf(r, d), enrol); code(err) != plxerr.AttestationFailed {
		t.Errorf("a replayed assertion: %v", err)
	}
}

// Verifies: SEC-037.
// A development build has keys, and none is named as proven; in production
// its evidence is refused.
func TestDevelopmentRequestKeyIsNeverProven(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	r := newRig(t)
	d := r.registerDevelopment(t, "development", "android", "1.0.0", "42") //nolint:contextcheck // the rig's helpers use their own background context.
	_, jwk := devicetest.NewKey(t)
	got, err := r.svc.EnrolRequestKey(ctx, identityOf(r, d), device.RequestKeyEnrolment{
		Challenge: r.challenge(t, "development"), KeyJWK: jwk, Evidence: developmentEvidence(), //nolint:contextcheck // as above
	})
	if err != nil || got.Proven() {
		t.Fatalf("EnrolRequestKey = %+v, %v", got, err)
	}
	if k := provenKeys(t, r, d)[device.KeyUseRequest]; k.JKT != got.JKT || k.Proven { //nolint:contextcheck // as above
		t.Errorf("request key = %+v", k)
	}
}
