// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package upstream

import (
	"bytes"
	"context"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"net/http"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// envelopeBytes is the room an answer needs beyond the body it carries.
const envelopeBytes = 1 << 20

// Prover makes the proof of a call with the runtime's proof key.
type Prover interface {
	// Proof returns a proof for one call of an RPC, named by its full
	// procedure, for a session, over the SHA-256 of the message. Each call
	// needs a new one.
	Proof(ctx context.Context, procedure, session string, body [sha256.Size]byte) (string, error)
}

// ClientOptions says how the other roles are reached. All of it but Limits is
// required.
type ClientOptions struct {
	// HTTP is the mutual-TLS client (httpx.NewInternalClient).
	HTTP *http.Client
	// GatewayURL is the address of the internal listener of the gateway role,
	// or of the api role, which serves the gateway as well. APIURL is that of
	// the api role, the only one that runs functions.
	GatewayURL, APIURL string
	RuntimeID          string
	Prover             Prover
	// Limits are those of the installation. They bound what is read of an
	// answer, and hold for a session that brings none; the zero value is the
	// registry's defaults.
	Limits limits.Set
}

// Client reaches the gateway and functions for every session of a process. It
// is safe for concurrent use.
type Client struct {
	gateway, functions runtimepbconnect.RuntimeGatewayServiceClient
	limits             limits.Set
}

// NewClient returns a client. It makes no call.
func NewClient(o ClientOptions) (*Client, error) {
	// The default transport shows no client certificate and is no registered
	// destination (SEC-163), so there is nothing to fall back to.
	if o.HTTP == nil || o.HTTP.Transport == nil || o.GatewayURL == "" || o.APIURL == "" || o.RuntimeID == "" || o.Prover == nil {
		return nil, errors.New("upstream: the HTTP client with its transport, the addresses of the gateway and of the api role, the runtime's identifier and the prover are required")
	}
	if o.Limits.IsZero() {
		o.Limits = limits.Defaults()
	}
	client := *o.HTTP
	client.Transport = &transport{next: o.HTTP.Transport, runtimeID: o.RuntimeID, prover: o.Prover}
	most := connect.WithReadMaxBytes(int(min(max(
		o.Limits.Get(limits.GatewayResponseBytes), o.Limits.Get(limits.FunctionOutputSize),
		o.Limits.Get(limits.UssdDelegateResponseBytes), o.Limits.Get(limits.UserDataDelegateResponseBytes),
	)+envelopeBytes, 1<<31-1)))
	return &Client{
		gateway:   runtimepbconnect.NewRuntimeGatewayServiceClient(&client, o.GatewayURL, most),
		functions: runtimepbconnect.NewRuntimeGatewayServiceClient(&client, o.APIURL, most),
		limits:    o.Limits,
	}, nil
}

// Evidence is what was verified of the person of a session by now.
type Evidence struct {
	// Token is the institution's token, the zero Token before a PIN was
	// verified (USSD-022).
	Token delegate.Token
	// Factors are "sim", "pin" and "inapp".
	Factors []string
	// SIMUnknown says that the operator gives no SIM-swap answer. A SIM that was
	// swapped is not unknown (USSD-025).
	SIMUnknown bool
	// ExceptionID names the exception the session relies on, or is empty
	// (USSD-026).
	ExceptionID string
}

// Session is the session calls are made for.
type Session struct {
	ID                   string
	AppID, EnvironmentID string
	// Channel is the text channel, "ussd".
	Channel string
	// Limits are those in force for the app (LIM-002); the zero value is the
	// client's.
	Limits limits.Set
	// Evidence is asked before each call; nil is a session that knows nothing
	// of its person. Its error, such as that of an expired token, ends the
	// call.
	Evidence func(ctx context.Context) (Evidence, error)
}

// Host makes the calls of one session. It is the Call and the Invoke of a
// textrt.Host, and opens the challenges of transactions. It is safe for
// concurrent use.
type Host struct {
	c *Client
	s Session
}

// Session returns what makes the calls of a session.
func (c *Client) Session(s Session) (*Host, error) {
	if s.ID == "" || s.AppID == "" || s.EnvironmentID == "" || s.Channel == "" {
		return nil, errors.New("upstream: a session has an identifier, an app, an environment and a channel")
	}
	if s.Limits.IsZero() {
		s.Limits = c.limits
	}
	return &Host{c: c, s: s}, nil
}

// proven is what the proof of a call says besides its message.
type proven struct{ procedure, session string }

// provenKey is the context key of proven.
type provenKey struct{}

// transport puts the proof on a request. Only here are the bytes of the message
// known as they are sent, which is what the gateway hashes.
type transport struct {
	next      http.RoundTripper
	runtimeID string
	prover    Prover
}

// RoundTrip proves a request and sends it.
func (t *transport) RoundTrip(r *http.Request) (*http.Response, error) {
	var body []byte
	if r.Body != nil {
		var err error
		body, err = io.ReadAll(r.Body)
		if err = errors.Join(err, r.Body.Close()); err != nil {
			return nil, fmt.Errorf("upstream: read the message: %w", err)
		}
	}
	p, ok := r.Context().Value(provenKey{}).(proven)
	if !ok {
		return nil, errors.New("upstream: a request that belongs to no session")
	}
	proof, err := t.prover.Proof(r.Context(), p.procedure, p.session, sha256.Sum256(body))
	if err != nil {
		return nil, fmt.Errorf("upstream: prove the call: %w", err)
	}
	r = r.Clone(r.Context())
	r.Header.Set(runtimeproof.HeaderRuntimeID, t.runtimeID)
	r.Header.Set(runtimeproof.Header, proof)
	// A proof is good for one attempt, so there is no GetBody: the transport
	// must not send the same request twice.
	r.Body, r.ContentLength, r.GetBody = io.NopCloser(bytes.NewReader(body)), int64(len(body)), nil
	return t.next.RoundTrip(r) //nolint:wrapcheck // the RPC client tells transport errors apart
}
