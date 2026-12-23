// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"maps"
	"net/netip"
	"slices"
	"strings"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

const (
	// callbackPrefix is where the ussd role serves the connections that are
	// called over HTTP.
	callbackPrefix = "/ussd/v1/gateways/"
	// pathSecretBytes makes the last part of an address 256 bits, which
	// nobody finds by trying.
	pathSecretBytes = 32
)

// Settings are what a person fills in for a connection.
type Settings struct {
	Name string
	// Values are the plain fields of the profile by name. An empty one has
	// the profile's default.
	Values map[string]string
	// Secrets are the secret fields to store. In an update an absent one
	// stays as it is and an empty one is removed.
	Secrets map[string]string
	// Networks are the CIDR ranges the gateway calls from (USSD-011).
	Networks []string
	// Region is the ISO 3166-1 code of the country the endpoint stands in,
	// or "" when it is not declared (USSD-037).
	Region string
}

// Created is a new connection.
type Created struct {
	Adapter Adapter
	// CallbackPath is the path the operator calls, or "" for a connection
	// nobody calls. It ends in a secret that is not stored, so it goes to the
	// person who asked and nowhere else.
	CallbackPath string
}

// parsed is a Settings whose form is right.
type parsed struct {
	name string
	// values are the plain fields that are not empty, and encoded is how they
	// are stored.
	values  map[string]string
	encoded []byte
	// secrets are the secret fields to store, and removed those to remove.
	secrets  map[string]string
	removed  []string
	networks []netip.Prefix
	region   string
}

// parse checks the form of what was filled in.
func parse(in Settings) (parsed, error) {
	out := parsed{name: strings.TrimSpace(in.Name), region: in.Region, values: map[string]string{}, secrets: map[string]string{}}
	if err := checkName(out.name); err != nil {
		return parsed{}, err
	}
	if err := checkRegion(in.Region); err != nil {
		return parsed{}, err
	}
	for _, fields := range []map[string]string{in.Values, in.Secrets} {
		if err := checkText(fields); err != nil {
			return parsed{}, err
		}
	}
	if _, ok := in.Secrets[fieldPathSecret]; ok {
		return parsed{}, plxerr.New(plxerr.InvalidFormat, "the field %s is drawn by the server and cannot be filled in", fieldPathSecret)
	}
	for name, v := range in.Values {
		if v != "" {
			out.values[name] = v
		}
	}
	for name, v := range in.Secrets {
		if v != "" {
			out.secrets[name] = v
		} else {
			out.removed = append(out.removed, name)
		}
	}
	slices.Sort(out.removed)
	var err error
	if out.encoded, err = json.Marshal(out.values); err != nil {
		return parsed{}, fmt.Errorf("connections: %w", err)
	}
	out.networks, err = parseNetworks(in.Networks)
	return out, err
}

// Create configures a connection from a profile. It serves nothing until a
// short code is given to it with Switch. It needs ussd.adapters.manage
// (USSD-002).
func (s *Service) Create(ctx context.Context, p auth.Principal, profileID string, in Settings) (Created, error) {
	if err := p.Authorize(auth.USSDAdaptersManage); err != nil {
		return Created{}, fmt.Errorf("connections: %w", err)
	}
	set, err := parse(in)
	if err != nil {
		return Created{}, err
	}
	prof, err := s.profileOf(profileID)
	if err != nil {
		return Created{}, err
	}
	if err := s.checkSimulator(prof); err != nil {
		return Created{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Created{}, fmt.Errorf("connections: %w", err)
	}
	var out Created
	var pathHash []byte
	if called(prof.Kind) {
		var secret string
		secret, pathHash = drawPathSecret()
		out.CallbackPath = callbackPrefix + id + "/" + secret
		if hasPathSecret(prof) {
			set.secrets[fieldPathSecret] = secret
		}
	}
	if err := check(prof, set.values, set.secrets, set.networks); err != nil {
		return Created{}, err
	}
	sealed, err := s.seal(ctx, id, set.secrets)
	if err != nil {
		return Created{}, err
	}
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		if err := s.checkRoom(ctx, tx, p.OrganizationID); err != nil {
			return err
		}
		err := dbgen.New(tx).InsertUssdAdapter(ctx, dbgen.InsertUssdAdapterParams{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), Name: set.name, Profile: prof.ID, Kind: prof.Kind,
			Values: set.encoded, AllowedNetworks: set.networks, Region: set.region, PathSecretHash: pathHash,
			At: storage.Timestamp(s.now()), By: p.Actor().Display,
		})
		if err != nil {
			return storeFailure(err)
		}
		if err := putSecrets(ctx, tx, p.OrganizationID, id, sealed); err != nil {
			return err
		}
		if out.Adapter, err = s.read(ctx, tx, id); err != nil {
			return err
		}
		return s.audit(ctx, tx, p, audit.USSDAdapterCreated, targetAdapter, id, "profile "+prof.ID+fieldsDetail("; set ", created(set)))
	})
	if err != nil {
		return Created{}, err
	}
	return out, nil
}

// drawPathSecret draws the last part of an address and what is stored of it.
func drawPathSecret() (secret string, hash []byte) {
	b := make([]byte, pathSecretBytes)
	_, _ = rand.Read(b) // it never fails: the process stops without randomness
	secret = base64.RawURLEncoding.EncodeToString(b)
	sum := sha256.Sum256([]byte(secret))
	return secret, sum[:]
}

// checkRoom refuses a connection beyond the number the organisation may
// have.
func (s *Service) checkRoom(ctx context.Context, tx pgx.Tx, organizationID string) error {
	set, err := s.o.Limits(ctx, tx, organizationID)
	if err != nil {
		return fmt.Errorf("connections: read the limits: %w", err)
	}
	q := dbgen.New(tx)
	if err := q.LockUssdAdapterOrganization(ctx, organizationID); err != nil {
		return fmt.Errorf("connections: lock the connections: %w", err)
	}
	have, err := q.CountUssdAdapters(ctx)
	if err != nil {
		return fmt.Errorf("connections: count the connections: %w", err)
	}
	if allowed := set.Get(limits.UssdAdaptersPerOrganization); have >= allowed {
		return plxerr.New(plxerr.LimitExceeded, "the organisation has %d USSD connections; ussd.adaptersPerOrganization allows %d", have, allowed)
	}
	return nil
}

// created names what a new connection was given.
func created(set parsed) []string {
	out := append(slices.Sorted(maps.Keys(set.values)), slices.Sorted(maps.Keys(set.secrets))...)
	if len(set.networks) > 0 {
		out = append(out, "allowed networks")
	}
	if set.region != "" {
		out = append(out, "region")
	}
	return out
}

// fieldsDetail is the part of an audit entry that names fields.
func fieldsDetail(intro string, names []string) string {
	if len(names) == 0 {
		return ""
	}
	return intro + strings.Join(names, ", ")
}

// Delete removes a connection that serves no short code. It needs
// ussd.adapters.manage.
func (s *Service) Delete(ctx context.Context, p auth.Principal, id string) error {
	if err := p.Authorize(auth.USSDAdaptersManage); err != nil {
		return fmt.Errorf("connections: %w", err)
	}
	uid, err := storage.UUID(id)
	if err != nil {
		return invalidID("connection")
	}
	return s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, err := q.LockUssdAdapter(ctx, uid)
		if err != nil {
			return readFailure(err, noAdapter())
		}
		// The foreign key decides, so that a switch at the same moment cannot
		// leave a code with a connection that is gone.
		if err := q.DeleteUssdAdapter(ctx, uid); violates(err, foreignKeyViolation) {
			return plxerr.New(plxerr.PreconditionFailed, "the connection serves a short code; switch the code to another one first")
		} else if err != nil {
			return fmt.Errorf("connections: remove the connection: %w", err)
		}
		return s.audit(ctx, tx, p, audit.USSDAdapterDeleted, targetAdapter, storage.ID(uid), "profile "+row.Profile)
	})
}

// seal encrypts the secrets of a connection. Each is bound to its
// connection and field, so a sealed secret copied elsewhere does not open.
func (s *Service) seal(ctx context.Context, id string, secrets map[string]string) (map[string]signing.Sealed, error) {
	out := make(map[string]signing.Sealed, len(secrets))
	for name, v := range secrets {
		sealed, err := signing.Seal(ctx, s.o.Crypter, []byte(v), binding(id, name))
		if err != nil {
			return nil, fmt.Errorf("connections: seal a secret: %w", err)
		}
		out[name] = sealed
	}
	return out, nil
}

// binding ties a sealed secret to its place.
func binding(id, name string) []byte { return []byte("ussd-adapter-secret:" + id + ":" + name) }

// putSecrets stores sealed secrets. The hint of a sealed value, its last
// characters, is left out: a password of eight characters has none to spare.
func putSecrets(ctx context.Context, tx pgx.Tx, organizationID, id string, sealed map[string]signing.Sealed) error {
	q := dbgen.New(tx)
	owner, adapter := storage.MustUUID(organizationID), storage.MustUUID(id)
	for _, name := range slices.Sorted(maps.Keys(sealed)) {
		v := sealed[name]
		if err := q.PutUssdAdapterSecret(ctx, dbgen.PutUssdAdapterSecretParams{
			AdapterID: adapter, OrganizationID: owner, Name: name, Ciphertext: v.Ciphertext, WrappedKey: v.WrappedKey, KeyID: v.KeyID,
		}); err != nil {
			return fmt.Errorf("connections: store a secret: %w", err)
		}
	}
	return nil
}

// storeFailure turns the violation of the name's index into the caller's
// refusal.
func storeFailure(err error) error {
	if violates(err, uniqueViolation) {
		return plxerr.New(plxerr.ResourceExists, "the organisation has a USSD connection with this name")
	}
	return fmt.Errorf("connections: store the connection: %w", err)
}
