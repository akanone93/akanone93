// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"crypto/tls"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
)

// Purpose is what a delegate does for an app.
type Purpose string

// The purposes.
const (
	// PurposeAuth identifies people and verifies their PIN (USSD-020).
	PurposeAuth Purpose = "auth"
	// PurposeStorage keeps the data a phone would keep (ADR-0128).
	PurposeStorage Purpose = "storage"
)

// Transport is how a delegate is reached.
type Transport string

// The transports.
const (
	// TransportHTTPS is an endpoint of the institution, over mutual TLS.
	TransportHTTPS Transport = "https"
	// TransportFunction is a Plux Function of the app.
	TransportFunction Transport = "function"
)

// SecretClientKey names the private key of the client certificate, as PEM,
// among the secrets of a delegate.
const SecretClientKey = "clientKey" //nolint:gosec // the name of a field, not a key

// targetDelegate is the audit log's name for a delegate.
const targetDelegate = "ussd_delegate"

// DelegateSettings are what a person fills in for a delegate.
type DelegateSettings struct {
	Transport Transport
	// Endpoint is the address of an https delegate, and Function the name of
	// a function one.
	Endpoint, Function string
	// ServerRoots are the certificates the endpoint's one must chain to, as
	// PEM; "" trusts the public roots.
	ServerRoots string
	// ClientCertificate is what Plux shows the endpoint, as PEM, and ClientKey
	// its private key. An empty key keeps the stored one, which only the
	// certificate it was stored with can use.
	ClientCertificate, ClientKey string
	// Region is the ISO 3166-1 code of the country the endpoint stands in, or
	// "" when it is not declared (USSD-037).
	Region string
	// AllowPrivate lets the endpoint stand at a private or loopback address.
	// Link-local, metadata and reserved addresses stay refused (SEC-163).
	AllowPrivate bool
	// Enabled puts the delegate in service.
	Enabled bool
}

// String hides the settings, which can hold a private key.
func (DelegateSettings) String() string { return "delegate settings:redacted" }

// GoString hides the settings from %#v.
func (DelegateSettings) GoString() string { return "delegate settings:redacted" }

// Delegate is a configured delegate without its secret.
type Delegate struct {
	ID             string
	OrganizationID string
	App            AppTarget
	Purpose        Purpose
	Transport      Transport
	Endpoint       string
	Function       string
	ServerRoots    string
	// ClientCertificate is public; ClientKeySet says that its key is stored.
	ClientCertificate string
	ClientKeySet      bool
	Region            string
	AllowPrivate      bool
	// OutsideResidencyRegion warns that the endpoint is not declared to stand
	// in the installation's data-residency region (USSD-037). A function runs
	// in the installation itself.
	OutsideResidencyRegion bool
	Enabled                bool
	// Keys are the institution's public keys, the newest of each use first.
	Keys      []InstitutionKey
	Version   int64
	CreatedAt time.Time
	UpdatedAt time.Time
}

// noDelegate refuses a delegate the app does not have.
func noDelegate() error { return plxerr.New(plxerr.ResourceNotFound, "no such delegate") }

// checkPurpose refuses a purpose that is none.
func checkPurpose(p Purpose) error {
	if p != PurposeAuth && p != PurposeStorage {
		return plxerr.New(plxerr.InvalidEnumValue, "the purpose of a delegate is %q or %q", PurposeAuth, PurposeStorage)
	}
	return nil
}

// GetDelegate returns the delegate of an app. It needs ussd.view.
func (s *Service) GetDelegate(ctx context.Context, p auth.Principal, app AppTarget, purpose Purpose) (Delegate, error) {
	if err := p.AuthorizeEnvironment(auth.USSDView, app.App, app.Environment); err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	if err := checkPurpose(purpose); err != nil {
		return Delegate{}, err
	}
	var out Delegate
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		row, err := delegateOf(ctx, tx, app, purpose)
		if err != nil {
			return err
		}
		out, err = s.delegate(ctx, tx, app, row)
		return err
	})
	return out, err
}

// delegateOf finds the delegate of an app.
func delegateOf(ctx context.Context, tx pgx.Tx, app AppTarget, purpose Purpose) (dbgen.UssdDelegate, error) {
	where, err := find(ctx, tx, app)
	if err != nil {
		return dbgen.UssdDelegate{}, err
	}
	row, err := dbgen.New(tx).GetUssdDelegate(ctx, dbgen.GetUssdDelegateParams{AppID: where.app, EnvironmentID: where.env.ID, Purpose: string(purpose)})
	if err != nil {
		return dbgen.UssdDelegate{}, readFailure(err, noDelegate())
	}
	return row, nil
}

// PutDelegate configures the delegate of an app for a purpose. version is the
// one it replaces, zero for the first. An auth delegate is put in service
// only with a PIN key of the institution, so it is created switched off. It
// needs ussd.manage (USSD-020).
func (s *Service) PutDelegate(ctx context.Context, p auth.Principal, app AppTarget, purpose Purpose, in DelegateSettings, version int64) (Delegate, error) {
	if err := p.AuthorizeEnvironment(auth.USSDManage, app.App, app.Environment); err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	if err := s.checkSettings(purpose, in); err != nil {
		return Delegate{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Delegate{}, fmt.Errorf("registry: %w", err)
	}
	if version != 0 {
		// The seal is bound to the delegate, so its identifier comes first.
		if id, err = s.delegateID(ctx, p, app, purpose); err != nil {
			return Delegate{}, err
		}
	}
	// Sealing may ask a key service, which is no reason to hold a transaction.
	var sealed *signing.Sealed
	if in.ClientKey != "" {
		v, err := signing.Seal(ctx, s.o.Crypter, []byte(in.ClientKey), binding(id, SecretClientKey))
		if err != nil {
			return Delegate{}, fmt.Errorf("registry: seal a secret: %w", err)
		}
		sealed = &v
	}
	var out Delegate
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		row, changed, err := s.storeDelegate(ctx, tx, p, app, purpose, id, in, sealed != nil, version)
		if err != nil {
			return err
		}
		if err := putClientKey(ctx, tx, row, in, sealed); err != nil {
			return err
		}
		if out, err = s.delegate(ctx, tx, app, row); err != nil {
			return err
		}
		detail := fmt.Sprintf("%s in %s: %s", purpose, app.Environment, state(row.Enabled))
		if len(changed) > 0 {
			detail += "; changed " + strings.Join(changed, ", ")
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDDelegateSet, targetDelegate, id, detail)
	})
	if err != nil {
		return Delegate{}, err
	}
	return out, nil
}

// state says in an audit entry whether a delegate is in service.
func state(enabled bool) string {
	if enabled {
		return "in service"
	}
	return "switched off"
}

// delegateID finds the identifier of a delegate that is to be changed.
func (s *Service) delegateID(ctx context.Context, p auth.Principal, app AppTarget, purpose Purpose) (id string, err error) {
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		row, err := delegateOf(ctx, tx, app, purpose)
		id = storage.ID(row.ID)
		return err
	})
	return id, err
}

// storeDelegate writes the row and names what changed. newKey says that a
// client key comes with it.
func (s *Service) storeDelegate(ctx context.Context, tx pgx.Tx, p auth.Principal, app AppTarget, purpose Purpose, id string, in DelegateSettings, newKey bool, version int64) (dbgen.UssdDelegate, []string, error) {
	where, err := find(ctx, tx, app)
	if err != nil {
		return dbgen.UssdDelegate{}, nil, err
	}
	if in.Transport == TransportFunction {
		if err := s.checkFunction(ctx, tx, app.App, in.Function); err != nil {
			return dbgen.UssdDelegate{}, nil, err
		}
	}
	q, now, by := dbgen.New(tx), storage.Timestamp(s.now()), p.Actor().Display
	if version == 0 {
		if err := s.checkReady(ctx, tx, purpose, in, dbgen.UssdDelegate{ID: storage.MustUUID(id)}, newKey); err != nil {
			return dbgen.UssdDelegate{}, nil, err
		}
		row, err := q.InsertUssdDelegate(ctx, dbgen.InsertUssdDelegateParams{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), AppID: where.app, EnvironmentID: where.env.ID,
			Purpose: string(purpose), Transport: string(in.Transport), Endpoint: in.Endpoint, FunctionName: in.Function,
			ServerRoots: in.ServerRoots, ClientCertificate: in.ClientCertificate, Region: in.Region, Enabled: in.Enabled,
			AllowPrivateAddresses: in.AllowPrivate, At: now, By: by,
		})
		if errors.Is(err, pgx.ErrNoRows) {
			return row, nil, changedSince("the delegate", version)
		}
		if err != nil {
			return row, nil, fmt.Errorf("registry: store the delegate: %w", err)
		}
		return row, differing(dbgen.UssdDelegate{}, in, newKey), nil
	}
	before, err := q.LockUssdDelegate(ctx, storage.MustUUID(id))
	if err != nil {
		return before, nil, readFailure(err, noDelegate())
	}
	if before.Version != version {
		return before, nil, changedSince("the delegate", version)
	}
	if err := s.checkReady(ctx, tx, purpose, in, before, newKey); err != nil {
		return before, nil, err
	}
	row, err := q.UpdateUssdDelegate(ctx, dbgen.UpdateUssdDelegateParams{
		ID: before.ID, Transport: string(in.Transport), Endpoint: in.Endpoint, FunctionName: in.Function, ServerRoots: in.ServerRoots,
		ClientCertificate: in.ClientCertificate, Region: in.Region, Enabled: in.Enabled,
		AllowPrivateAddresses: in.AllowPrivate, At: now, By: by,
	})
	if err != nil {
		return row, nil, fmt.Errorf("registry: store the delegate: %w", err)
	}
	return row, differing(before, in, newKey), nil
}

// putClientKey stores the key that came with the settings, or removes the
// stored one with its certificate.
func putClientKey(ctx context.Context, tx pgx.Tx, row dbgen.UssdDelegate, in DelegateSettings, sealed *signing.Sealed) error {
	q := dbgen.New(tx)
	if in.ClientCertificate == "" {
		if err := q.DeleteUssdDelegateSecrets(ctx, row.ID); err != nil {
			return fmt.Errorf("registry: remove a secret: %w", err)
		}
		return nil
	}
	if sealed == nil {
		return nil
	}
	if err := q.PutUssdDelegateSecret(ctx, dbgen.PutUssdDelegateSecretParams{
		DelegateID: row.ID, OrganizationID: row.OrganizationID, Name: SecretClientKey,
		Ciphertext: sealed.Ciphertext, WrappedKey: sealed.WrappedKey, KeyID: sealed.KeyID,
	}); err != nil {
		return fmt.Errorf("registry: store a secret: %w", err)
	}
	return nil
}

// differing names the fields that differ from a stored delegate.
func differing(before dbgen.UssdDelegate, in DelegateSettings, newKey bool) []string {
	var out []string
	for _, f := range []struct {
		name       string
		was, isNow string
	}{
		{"transport", before.Transport, string(in.Transport)},
		{"endpoint", before.Endpoint, in.Endpoint},
		{"function", before.FunctionName, in.Function},
		{"server roots", before.ServerRoots, in.ServerRoots},
		{"client certificate", before.ClientCertificate, in.ClientCertificate},
		{"region", before.Region, in.Region},
		{"private addresses", strconv.FormatBool(before.AllowPrivateAddresses), strconv.FormatBool(in.AllowPrivate)},
	} {
		if f.was != f.isNow {
			out = append(out, f.name)
		}
	}
	if newKey {
		out = append(out, SecretClientKey)
	}
	return out
}

// DeleteDelegate removes the delegate of an app with its keys. It needs
// ussd.manage.
func (s *Service) DeleteDelegate(ctx context.Context, p auth.Principal, app AppTarget, purpose Purpose, version int64) error {
	if err := p.AuthorizeEnvironment(auth.USSDManage, app.App, app.Environment); err != nil {
		return fmt.Errorf("registry: %w", err)
	}
	if err := checkPurpose(purpose); err != nil {
		return err
	}
	return s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		found, err := delegateOf(ctx, tx, app, purpose)
		if err != nil {
			return err
		}
		q := dbgen.New(tx)
		row, err := q.LockUssdDelegate(ctx, found.ID)
		if err != nil {
			return readFailure(err, noDelegate())
		}
		if row.Version != version {
			return changedSince("the delegate", version)
		}
		if err := q.DeleteUssdDelegate(ctx, row.ID); err != nil {
			return fmt.Errorf("registry: remove the delegate: %w", err)
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDDelegateDeleted, targetDelegate, storage.ID(row.ID),
			fmt.Sprintf("%s in %s", purpose, app.Environment))
	})
}

// checkSettings checks the form of what was filled in. No value appears in
// an error.
func (s *Service) checkSettings(purpose Purpose, in DelegateSettings) error {
	if err := checkPurpose(purpose); err != nil {
		return err
	}
	if in.Region != "" && !regionForm.MatchString(in.Region) {
		return plxerr.New(plxerr.InvalidFormat, "the region is an ISO 3166-1 code of two capital letters")
	}
	switch in.Transport {
	case TransportHTTPS:
		if in.Function != "" {
			return plxerr.New(plxerr.InvalidFormat, "an https delegate has no function")
		}
		if len(in.Endpoint) > maxText {
			return plxerr.New(plxerr.InvalidFormat, "the field endpoint is at most %d bytes", maxText)
		}
		if err := connections.CheckEndpoint("endpoint", in.Endpoint, PolicyFor(s.o.Policy, in.AllowPrivate)); err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		return s.checkCertificates(in)
	case TransportFunction:
		if in.Endpoint != "" || in.ServerRoots != "" || in.ClientCertificate != "" || in.ClientKey != "" || in.Region != "" || in.AllowPrivate {
			return plxerr.New(plxerr.InvalidFormat, "a function delegate has a function and nothing else")
		}
		return checkText("the name of a function", in.Function, 2*maxName)
	}
	return plxerr.New(plxerr.InvalidEnumValue, "the transport of a delegate is %q or %q", TransportHTTPS, TransportFunction)
}

// checkCertificates checks the PEM fields. The errors of the parser can
// quote their input, so they are left out.
func (s *Service) checkCertificates(in DelegateSettings) error {
	if len(in.ServerRoots) > maxText || len(in.ClientCertificate) > maxText || len(in.ClientKey) > maxText {
		return plxerr.New(plxerr.InvalidFormat, "a certificate or a key is at most %d bytes of PEM", maxText)
	}
	if _, err := httpx.ClientTLS(httpx.ClientTLSOptions{RootsPEM: []byte(in.ServerRoots)}); err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the server roots hold no PEM certificate")
	}
	if in.ClientKey == "" {
		return nil
	}
	pair, err := tls.X509KeyPair([]byte(in.ClientCertificate), []byte(in.ClientKey))
	if err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the client certificate and its key are not a pair in PEM")
	}
	if pair.Leaf != nil && !s.now().Before(pair.Leaf.NotAfter) {
		return plxerr.New(plxerr.InvalidFormat, "the client certificate has expired")
	}
	return nil
}

// checkReady refuses settings that do not fit what is stored: a certificate
// without its key, and a delegate in service that could not do its work. A
// delegate that is new has only its identifier.
func (s *Service) checkReady(ctx context.Context, tx pgx.Tx, purpose Purpose, in DelegateSettings, before dbgen.UssdDelegate, newKey bool) error {
	if in.ClientCertificate != "" && !newKey && in.ClientCertificate != before.ClientCertificate {
		return plxerr.New(plxerr.InvalidFormat, "a new client certificate needs its key")
	}
	if !in.Enabled {
		return nil
	}
	if in.Transport == TransportHTTPS && in.ClientCertificate == "" {
		return plxerr.New(plxerr.PreconditionFailed, "a delegate in service is called over mutual TLS and needs a client certificate")
	}
	if purpose != PurposeAuth {
		return nil
	}
	keys, err := dbgen.New(tx).ListInstitutionKeys(ctx, before.ID)
	if err != nil {
		return fmt.Errorf("registry: list the keys: %w", err)
	}
	if !slices.ContainsFunc(keys, func(k dbgen.InstitutionKey) bool { return KeyUse(k.KeyUse) == UsePIN && lasting(k, s.now()) }) {
		return plxerr.New(plxerr.PreconditionFailed, "an auth delegate in service needs a key of the institution to seal PINs to; add one first")
	}
	return nil
}

// delegate converts a row and adds its keys.
func (s *Service) delegate(ctx context.Context, tx pgx.Tx, app AppTarget, r dbgen.UssdDelegate) (Delegate, error) {
	keys, err := dbgen.New(tx).ListInstitutionKeys(ctx, r.ID)
	if err != nil {
		return Delegate{}, fmt.Errorf("registry: list the keys: %w", err)
	}
	out := Delegate{
		ID: storage.ID(r.ID), OrganizationID: storage.ID(r.OrganizationID), App: app, Purpose: Purpose(r.Purpose), Transport: Transport(r.Transport),
		Endpoint: r.Endpoint, Function: r.FunctionName, ServerRoots: r.ServerRoots, ClientCertificate: r.ClientCertificate,
		// A certificate is never stored without its key.
		ClientKeySet: r.ClientCertificate != "", Region: r.Region, AllowPrivate: r.AllowPrivateAddresses, Enabled: r.Enabled, Version: r.Version,
		OutsideResidencyRegion: Transport(r.Transport) == TransportHTTPS && s.outside(r.Region),
		CreatedAt:              storage.Time(r.CreatedAt), UpdatedAt: storage.Time(r.UpdatedAt),
	}
	for _, k := range keys {
		out.Keys = append(out.Keys, keyOf(k))
	}
	return out, nil
}

// binding ties a sealed secret to its place.
func binding(id, name string) []byte { return []byte("ussd-delegate-secret:" + id + ":" + name) }
