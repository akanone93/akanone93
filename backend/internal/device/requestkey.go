// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package device

import (
	"context"
	"crypto/ecdsa"
	"crypto/x509"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/attest/keyattest"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// The uses of the keys that an assertion names (SEC-037).
const (
	KeyUseRequest      = "request"
	KeyUseConfirmation = "confirmation"
)

// ProvenKey is what the server knows of a key that a device uses towards
// the application (SEC-037).
type ProvenKey struct {
	// Use is KeyUseRequest or KeyUseConfirmation.
	Use string `json:"use"`
	// JKT is the key's RFC 7638 thumbprint.
	JKT string `json:"jkt"`
	// Proven says whether Apple's or Google's evidence proved that the key
	// lies in secure hardware.
	Proven bool `json:"proven"`
}

// proven reports whether evidence of a platform put a key into secure
// hardware: what a device says about itself never does.
func proven(storage KeyStorage, provider string) bool {
	return storage.hardware() && (provider == scaProviderKeyAttestation || provider == scaProviderAppAttest)
}

// RequestKey is the key that signs a device's calls to the application
// (SEC-110).
type RequestKey struct {
	Public   *ecdsa.PublicKey
	JKT      string
	Storage  KeyStorage
	Provider string
}

// Proven reports whether the key is proven to lie in secure hardware.
func (k RequestKey) Proven() bool { return proven(k.Storage, k.Provider) }

// RequestKeyEnrolment is a request key that a registered device brings
// later.
type RequestKeyEnrolment struct {
	Challenge []byte
	KeyJWK    []byte
	Evidence  Evidence
}

// requestKeyEvidence is a request key with its Android Key Attestation
// chain.
type requestKeyEvidence struct {
	jwk     []byte
	chain   [][]byte
	android bool
}

func parseRequestKey(raw []byte) (*ecdsa.PublicKey, string, error) {
	key, _, jkt, err := parseKey(raw)
	if err != nil {
		return nil, "", plxerr.New(plxerr.InvalidFormat, "the request key is not an EC P-256 public key in JWK form")
	}
	return key, jkt, nil
}

// verifyRequestKey checks the request key that a device brings beside its
// registered keys, or returns nil when it brings none. On Android the key's
// own chain must be bound to the challenge and protect it as well as the
// DPoP key; elsewhere the evidence of the binding, which covers the
// thumbprint, vouches for it.
func (s *Service) verifyRequestKey(ctx context.Context, sub subject, p Proof, e requestKeyEvidence) (*RequestKey, error) {
	if len(e.jwk) == 0 {
		if len(e.chain) > 0 {
			return nil, plxerr.New(plxerr.AttestationFailed, "a key attestation chain came without a request key")
		}
		return nil, nil //nolint:nilnil // the device has no request key
	}
	key, jkt, err := parseRequestKey(e.jwk)
	if err != nil {
		return nil, err
	}
	out := &RequestKey{Public: key, JKT: jkt, Storage: p.KeyStorage, Provider: string(p.Provider)}
	if !e.android {
		if len(e.chain) > 0 {
			return nil, plxerr.New(plxerr.AttestationFailed, "the evidence is not from the android platform")
		}
		return out, nil
	}
	if len(e.chain) == 0 {
		return nil, plxerr.New(plxerr.AttestationFailed, "the request key needs a key attestation chain")
	}
	trust, err := s.trustOf(ctx, sub.appID)
	if err != nil {
		return nil, err
	}
	if s.attestors.KeyAttestation == nil || len(trust.AndroidPackages) == 0 {
		return nil, plxerr.New(plxerr.AttestationUnavailable, "Android attestation is not configured for this app")
	}
	res, err := s.attestors.KeyAttestation.Verify(ctx, e.chain, sub.challenge, keyattest.Policy{
		PackageNames: trust.AndroidPackages, SigningCertDigests: trust.AndroidCertDigests,
		RequireHardware: p.KeyStorage.hardware(),
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if res.PublicKey == nil || !res.PublicKey.Equal(key) {
		return nil, plxerr.New(plxerr.AttestationFailed, "the attested key is not the request key")
	}
	out.Storage, out.Provider = androidStorage(res), scaProviderKeyAttestation
	return out, nil
}

// EnrolRequestKey stores the request key of a registered device after
// verifying its evidence against a challenge this server issued (SEC-037).
// A device has one; another replaces it.
func (s *Service) EnrolRequestKey(ctx context.Context, d Identity, e RequestKeyEnrolment) (RequestKey, error) {
	row, err := s.deviceForReattestation(ctx, storage.MustUUID(d.DeviceID))
	if err != nil {
		return RequestKey{}, err
	}
	if err := e.Evidence.matches(row.Platform); err != nil {
		return RequestKey{}, err
	}
	appID, envID := storage.ID(row.AppID), storage.ID(row.EnvironmentID)
	conf, err := s.settingsFor(ctx, appID, envID)
	if err != nil {
		return RequestKey{}, err
	}
	if err := s.consumeChallenge(ctx, e.Challenge, appID, envID, conf.RegistrationChallengeTTL); err != nil {
		return RequestKey{}, err
	}
	production, err := s.environmentIsProduction(ctx, row.EnvironmentID)
	if err != nil {
		return RequestKey{}, err
	}
	key, counter, err := s.verifyRequestKeyEnrolment(ctx, row, production, e)
	if err != nil {
		return RequestKey{}, err
	}
	err = s.db.InTx(ctx, storage.Tenant{OrganizationID: storage.ID(row.OrganizationID)}, func(ctx context.Context, tx pgx.Tx) error {
		if err := putRequestKey(ctx, tx, row.ID, row.OrganizationID, *key); err != nil {
			return err
		}
		if counter != nil {
			if err := advanceCounter(ctx, tx, row, *counter); err != nil {
				return err
			}
		}
		return s.recordRequestKey(ctx, tx, row, *key)
	})
	if err != nil {
		return RequestKey{}, err //nolint:wrapcheck // InTx wraps its own failures
	}
	return *key, nil
}

func (s *Service) verifyRequestKeyEnrolment(ctx context.Context, row dbgen.Device, production bool, e RequestKeyEnrolment) (*RequestKey, *uint32, error) {
	if len(e.KeyJWK) == 0 {
		return nil, nil, plxerr.New(plxerr.MissingProperty, "the enrolment names no request key")
	}
	sub := subject{appID: storage.ID(row.AppID), challenge: e.Challenge}
	switch {
	case e.Evidence.Android != nil:
		key, err := s.verifyRequestKey(ctx, sub, Proof{KeyStorage: KeyStorage(row.KeyStorage)},
			requestKeyEvidence{jwk: e.KeyJWK, chain: e.Evidence.Android.KeyAttestationChain, android: true})
		return key, nil, err
	case e.Evidence.IOS != nil:
		_, jkt, err := parseRequestKey(e.KeyJWK)
		if err != nil {
			return nil, nil, err
		}
		_, scaJKT, _, err := s.registeredKeyThumbprints(ctx, row)
		if err != nil {
			return nil, nil, err
		}
		counter, err := s.verifyKeyAssertion(ctx, row, scaJKT, jkt, e.Challenge, e.Evidence)
		if err != nil {
			return nil, nil, err
		}
		key, err := s.verifyRequestKey(ctx, sub, Proof{KeyStorage: KeyStorageSecureEnclave, Provider: ProviderAppAttest}, requestKeyEvidence{jwk: e.KeyJWK})
		return key, &counter, err
	case production:
		return nil, nil, plxerr.New(plxerr.DevProviderInProduction, "the development provider is not accepted in a production environment")
	case !s.developmentProvider:
		return nil, nil, plxerr.New(plxerr.AttestationFailed, "the development provider is not enabled")
	default:
		key, err := s.verifyRequestKey(ctx, sub, Proof{KeyStorage: KeyStorageSoftware, Provider: ProviderDevelopment}, requestKeyEvidence{jwk: e.KeyJWK})
		return key, nil, err
	}
}

// putRequestKey stores a verified request key for a device.
func putRequestKey(ctx context.Context, tx pgx.Tx, device, organization pgtype.UUID, key RequestKey) error {
	der, err := x509.MarshalPKIXPublicKey(key.Public)
	if err != nil {
		return fmt.Errorf("device: encode the request key: %w", err)
	}
	err = dbgen.New(tx).UpsertDeviceRequestKey(ctx, dbgen.UpsertDeviceRequestKeyParams{
		DeviceID: device, OrganizationID: organization,
		PublicKey: der, Jkt: key.JKT, KeyStorage: string(key.Storage), AttestationProvider: key.Provider,
	})
	if err != nil {
		return fmt.Errorf("device: store the request key: %w", err)
	}
	return nil
}

func (s *Service) recordRequestKey(ctx context.Context, tx pgx.Tx, row dbgen.Device, key RequestKey) error {
	if s.audit == nil {
		return nil
	}
	_, err := s.audit.Append(ctx, tx, audit.Entry{
		OrganizationID: storage.ID(row.OrganizationID),
		Actor:          audit.Actor{Kind: "device", ID: storage.ID(row.ID), Display: "device " + storage.ID(row.ID)},
		Action:         audit.RequestKeyEnrolled, TargetKind: "device", TargetID: storage.ID(row.ID),
		Detail: fmt.Sprintf("jkt %s, storage %s, evidence %s", key.JKT, key.Storage, key.Provider),
	})
	if err != nil {
		return fmt.Errorf("device: %w", err)
	}
	return nil
}

// ProvenKeys returns the keys that a device uses towards the application,
// from the record of the server and never from the call (SEC-037).
func (s *Service) ProvenKeys(ctx context.Context, d Identity) ([]ProvenKey, error) {
	out := []ProvenKey{}
	err := s.db.InTx(ctx, storage.Tenant{OrganizationID: d.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q, id := dbgen.New(tx), storage.MustUUID(d.DeviceID)
		switch k, err := q.GetDeviceRequestKey(ctx, id); {
		case err == nil:
			out = append(out, ProvenKey{Use: KeyUseRequest, JKT: k.Jkt, Proven: proven(KeyStorage(k.KeyStorage), k.AttestationProvider)})
		case !errors.Is(err, pgx.ErrNoRows):
			return err //nolint:wrapcheck // wrapped below
		}
		switch k, err := q.GetDeviceSCAKey(ctx, id); {
		case err == nil:
			out = append(out, ProvenKey{Use: KeyUseConfirmation, JKT: k.Jkt, Proven: proven(KeyStorage(k.KeyStorage), k.AttestationProvider)})
		case !errors.Is(err, pgx.ErrNoRows):
			return err //nolint:wrapcheck // wrapped below
		}
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("device: read the keys: %w", err)
	}
	return out, nil
}
