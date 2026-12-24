// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"crypto/ecdh"
	"crypto/rand"
	"crypto/tls"
	"encoding/base64"
	"errors"
	"fmt"
	"net/url"
	"regexp"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

const (
	// testKeyID names the key a test PIN is sealed to. The institution has no
	// such key, which is what lets it tell a test from a person.
	testKeyID = "plux-test"
	// testLifetime satisfies the client; a test takes no token.
	testLifetime = time.Minute
)

// numberForm is a number in E.164.
var numberForm = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)

// TestResult says how a test call went.
type TestResult struct {
	// OK says that every step succeeded.
	OK bool
	// Steps are the steps that were made, in order. A failure ends the test.
	Steps []TestStep
}

// TestStep is one call of a test.
type TestStep struct {
	// Name is the operation: "identify" or "verify".
	Name string
	OK   bool
	// Problem says why it failed. It holds nothing of the reply.
	Problem string
}

// TestDelegate calls the auth delegate of an app as a session would, in
// service or not: identify with a number the caller names, then verify. No
// person's PIN is part of it. What verify carries is sealed to a key made for
// the call and dropped after it, so the institution cannot open it and the
// right answer is any outcome but "ok". The number is neither stored nor
// logged. It needs ussd.manage (USSD-020, STU-147).
func (s *Service) TestDelegate(ctx context.Context, p auth.Principal, app AppTarget, number string) (TestResult, error) {
	if err := p.AuthorizeEnvironment(auth.USSDManage, app.App, app.Environment); err != nil {
		return TestResult{}, fmt.Errorf("registry: %w", err)
	}
	if !numberForm.MatchString(number) {
		return TestResult{}, plxerr.New(plxerr.InvalidFormat, "the number is not in the international form, such as +251911000000")
	}
	client, id, err := s.testClient(ctx, p, app)
	if err != nil {
		return TestResult{}, err
	}
	from := delegate.Caller{
		App: app.App, Environment: app.Environment, Channel: string(ChannelUSSD), Session: "test-" + rand.Text(), MSISDN: number,
	}
	var out TestResult
	for _, step := range []struct {
		name string
		call func(context.Context, *delegate.Client, delegate.Caller) error
	}{{delegate.OpIdentify, testIdentify}, {delegate.OpVerify, testVerify}} {
		err := step.call(ctx, client, from)
		out.OK = err == nil
		out.Steps = append(out.Steps, TestStep{Name: step.name, OK: out.OK, Problem: problem(err)})
		if !out.OK {
			break
		}
	}
	last := out.Steps[len(out.Steps)-1]
	detail := app.Environment + ": every step succeeded"
	if !out.OK {
		detail = app.Environment + ": " + last.Name + " failed"
	}
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDDelegateTested, targetDelegate, id, detail)
	})
	return out, err
}

// testIdentify asks who the number belongs to; either answer is fine.
func testIdentify(ctx context.Context, c *delegate.Client, from delegate.Caller) error {
	_, err := c.Identify(ctx, from)
	return err //nolint:wrapcheck // problem reads it
}

// testVerify sends an envelope nobody can open.
func testVerify(ctx context.Context, c *delegate.Client, from delegate.Caller) error {
	key, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		return fmt.Errorf("registry: make a test key: %w", err)
	}
	bound := pinenv.Binding{App: from.App, Environment: from.Environment, Session: from.Session}
	_, _ = rand.Read(bound.Nonce[:]) // it never fails: the process stops without randomness
	envelope, err := pinenv.Seal([]byte("test"), key.PublicKey(), testKeyID, bound, nil)
	if err != nil {
		return fmt.Errorf("registry: seal the test: %w", err)
	}
	// A thumbprint is a hash, and no key has this one, so a token bound to it
	// would be of no use to anybody.
	thumbprint := make([]byte, 32)
	_, _ = rand.Read(thumbprint)
	reply, err := c.Verify(ctx, from, delegate.Verification{PIN: envelope, ProofKey: base64.RawURLEncoding.EncodeToString(thumbprint)})
	if err != nil {
		return err //nolint:wrapcheck // problem reads it
	}
	if reply.Outcome == delegate.OK {
		return plxerr.New(plxerr.AuthDelegateFailed, "the auth delegate accepted a PIN it cannot have read")
	}
	return nil
}

// problem says why a step failed. The delegate package keeps what a reply
// says out of its errors.
func problem(err error) string {
	if err == nil {
		return ""
	}
	var e *plxerr.Error
	if !errors.As(err, &e) {
		return "the test could not be made"
	}
	if e.Err != nil {
		return e.Message + ": " + e.Err.Error()
	}
	return e.Message
}

// testClient builds the client of a delegate from what is stored, and returns
// the delegate's identifier with it.
func (s *Service) testClient(ctx context.Context, p auth.Principal, app AppTarget) (*delegate.Client, string, error) {
	var row dbgen.UssdDelegate
	var sealed []dbgen.UssdDelegateSecret
	var set limits.Set
	if err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		if row, err = delegateOf(ctx, tx, app, PurposeAuth); err != nil {
			return err
		}
		if sealed, err = dbgen.New(tx).ListUssdDelegateSecrets(ctx, row.ID); err != nil {
			return fmt.Errorf("registry: read the secrets: %w", err)
		}
		if set, err = s.o.Limits(ctx, tx, p.OrganizationID, app.App); err != nil {
			return fmt.Errorf("registry: read the limits: %w", err)
		}
		return nil
	}); err != nil {
		return nil, "", err
	}
	id := storage.ID(row.ID)
	if Transport(row.Transport) != TransportHTTPS {
		return nil, "", plxerr.New(plxerr.PreconditionFailed, "the delegate is a function and has no endpoint to call; run the tests of the function")
	}
	secrets, err := s.open(ctx, sealed)
	if err != nil {
		return nil, "", err
	}
	transport, err := Dial(row.Endpoint, row.ServerRoots, row.ClientCertificate, secrets[SecretClientKey], s.o.Policy, set)
	if err != nil {
		return nil, "", err
	}
	client, err := delegate.New(delegate.Config{
		Transport: transport, MaxTokenLifetime: testLifetime, MaxReplyBytes: set.Get(limits.UssdDelegateResponseBytes),
	})
	if err != nil {
		return nil, "", fmt.Errorf("registry: %w", err)
	}
	return client, id, nil
}

// Line is what the connection to an https delegate is made of.
type Line struct {
	Endpoint, ServerRoots, ClientCertificate string
	// ClientKey is the private key of the certificate, a secret.
	ClientKey string
}

// String hides the line, which holds a private key.
func (Line) String() string { return "delegate line:redacted" }

// GoString hides the line from %#v.
func (Line) GoString() string { return "delegate line:redacted" }

// Dial builds the transport to an auth delegate from its fields: mutual TLS
// with the client certificate where there is one, the institution's roots,
// and only addresses the policy lets a connection reach. The test call and
// the sessions share it, so a test shows what a session will meet.
func Dial(endpoint, serverRoots, clientCertificate, clientKey string, policy httpx.Policy, set limits.Set) (*delegate.HTTPS, error) {
	return dial(Line{Endpoint: endpoint, ServerRoots: serverRoots, ClientCertificate: clientCertificate, ClientKey: clientKey},
		httpx.KindAuthDelegate, policy, time.Duration(set.Get(limits.UssdAPIBudget))*time.Millisecond, set.Get(limits.UssdDelegateResponseBytes))
}

// DialStorage builds the transport to a storage delegate (CHN-017) in the
// same way.
func DialStorage(l Line, policy httpx.Policy, set limits.Set) (*delegate.HTTPS, error) {
	return dial(l, httpx.KindStorageDelegate, policy,
		time.Duration(set.Get(limits.UserDataDelegateTimeout))*time.Millisecond, set.Get(limits.UserDataDelegateResponseBytes))
}

func dial(l Line, kind httpx.Kind, policy httpx.Policy, timeout time.Duration, reply int64) (*delegate.HTTPS, error) {
	u, err := url.Parse(l.Endpoint)
	if err != nil {
		return nil, errors.New("registry: the endpoint of the delegate is not an address")
	}
	o := httpx.ClientTLSOptions{ServerName: strings.TrimSuffix(u.Hostname(), "."), RootsPEM: []byte(l.ServerRoots)}
	if l.ClientCertificate != "" {
		pair, err := tls.X509KeyPair([]byte(l.ClientCertificate), []byte(l.ClientKey))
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
	client, err := httpx.NewClient(httpx.Options{Destination: kind, Policy: policy, TLS: config, Timeout: timeout})
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	out, err := delegate.NewHTTPS(l.Endpoint, client, reply)
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	return out, nil
}
