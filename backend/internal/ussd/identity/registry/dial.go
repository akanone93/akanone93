// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"crypto/tls"
	"errors"
	"fmt"
	"net/url"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// PolicyFor is the address policy of one delegate: the installation's, and with
// allowPrivate also loopback and private networks. Link-local addresses and the
// metadata services of clouds stay refused.
func PolicyFor(installation httpx.Policy, allowPrivate bool) httpx.Policy {
	if allowPrivate {
		installation.AllowLoopback, installation.AllowPrivate = true, true
	}
	return installation
}

// Dial builds the transport to an https auth delegate from its fields: mutual
// TLS with the client certificate where there is one, the institution's roots,
// and only addresses the policy lets a connection reach. The test call and
// the sessions share it, so a test shows what a session will meet.
func Dial(endpoint, serverRoots, clientCertificate, clientKey string, policy httpx.Policy, set limits.Set) (*delegate.HTTPS, error) {
	return dial(endpoint, serverRoots, clientCertificate, clientKey, policy, bounds{
		destination: httpx.KindAuthDelegate, timeout: set.Get(limits.UssdAPIBudget), reply: set.Get(limits.UssdDelegateResponseBytes),
	})
}

// DialStorage is Dial for a storage delegate, whose replies carry records and
// have limits of their own (CHN-017).
func DialStorage(endpoint, serverRoots, clientCertificate, clientKey string, policy httpx.Policy, set limits.Set) (*delegate.HTTPS, error) {
	return dial(endpoint, serverRoots, clientCertificate, clientKey, policy, bounds{
		destination: httpx.KindStorageDelegate, timeout: set.Get(limits.UserDataDelegateTimeout), reply: set.Get(limits.UserDataDelegateResponseBytes),
	})
}

// bounds are what differs between the delegates: which destination the
// connection counts as, how long a call may take in milliseconds and how large
// a reply may be.
type bounds struct {
	destination    httpx.Kind
	timeout, reply int64
}

func dial(endpoint, serverRoots, clientCertificate, clientKey string, policy httpx.Policy, b bounds) (*delegate.HTTPS, error) {
	u, err := url.Parse(endpoint)
	if err != nil {
		return nil, errors.New("registry: the endpoint of the delegate is not an address")
	}
	o := httpx.ClientTLSOptions{ServerName: strings.TrimSuffix(u.Hostname(), "."), RootsPEM: []byte(serverRoots)}
	if clientCertificate != "" {
		pair, err := tls.X509KeyPair([]byte(clientCertificate), []byte(clientKey))
		if err != nil {
			// The parser's message can quote its input.
			return nil, errors.New("registry: the client certificate of the delegate and its key are not a pair")
		}
		o.Certificate = &pair
	}
	config, err := httpx.ClientTLS(o)
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	client, err := httpx.NewClient(httpx.Options{
		Destination: b.destination, Policy: policy, TLS: config, Timeout: time.Duration(b.timeout) * time.Millisecond,
	})
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	out, err := delegate.NewHTTPS(endpoint, client, b.reply)
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	return out, nil
}

// StorageDelegate is the storage delegate in service for one environment of an
// app, ready to be called.
type StorageDelegate struct {
	EnvironmentID, Environment string
	// Function is the Plux Function that is the delegate, or "" for an
	// endpoint, which Transport then reaches.
	Function  string
	Transport delegate.Transport
}

// StorageDelegates returns the storage delegates in service for an app. It
// checks no permission: the caller acts on a data-subject request it has
// authorised (SEC-162).
//
// It reads them anew each time. A Reader may miss a delegate that was put into
// service seconds ago, and an erasure that skips an institution looks like one
// that was done.
func (s *Service) StorageDelegates(ctx context.Context, organization, app string) ([]StorageDelegate, error) {
	appID, err := storage.UUID(app)
	if err != nil {
		return nil, invalidID("app")
	}
	var rows []dbgen.ListUssdStorageDelegatesRow
	var set limits.Set
	sealed := map[string][]dbgen.UssdDelegateSecret{}
	if err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if rows, err = q.ListUssdStorageDelegates(ctx, appID); err != nil {
			return fmt.Errorf("registry: list the storage delegates: %w", err)
		}
		for _, row := range rows {
			if sealed[storage.ID(row.UssdDelegate.ID)], err = q.ListUssdDelegateSecrets(ctx, row.UssdDelegate.ID); err != nil {
				return fmt.Errorf("registry: read the secrets: %w", err)
			}
		}
		if set, err = s.o.Limits(ctx, tx, organization, app); err != nil {
			return fmt.Errorf("registry: read the limits: %w", err)
		}
		return nil
	}); err != nil {
		return nil, err //nolint:wrapcheck // wrapped above
	}
	out := make([]StorageDelegate, 0, len(rows))
	for _, row := range rows {
		d := row.UssdDelegate
		to := StorageDelegate{EnvironmentID: storage.ID(d.EnvironmentID), Environment: row.Environment}
		if Transport(d.Transport) == TransportFunction {
			to.Function = d.FunctionName
			out = append(out, to)
			continue
		}
		secrets, err := s.open(ctx, sealed[storage.ID(d.ID)])
		if err != nil {
			return nil, err
		}
		if to.Transport, err = DialStorage(d.Endpoint, d.ServerRoots, d.ClientCertificate, secrets[SecretClientKey], PolicyFor(s.o.Policy, d.AllowPrivateAddresses), set); err != nil {
			// The others are still asked, and this one says why it was not.
			to.Transport = delegate.TransportFunc(func(context.Context, string, []byte) ([]byte, error) { return nil, err })
		}
		out = append(out, to)
	}
	return out, nil
}
