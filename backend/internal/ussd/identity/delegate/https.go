// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate

import (
	"bytes"
	"context"
	"crypto/tls"
	"errors"
	"fmt"
	"net"
	"net/http"
	"net/http/httptrace"
	"net/url"
	"strconv"
	"sync/atomic"

	"github.com/nightCode42/plux3/backend/internal/httpx"
)

// HTTPS is the Transport to an institution's own endpoint.
type HTTPS struct {
	endpoint string
	client   *http.Client
	maxReply int64
}

// NewHTTPS returns a transport to endpoint. client comes from httpx.NewClient, with
// the installation's client certificate and the institution's root in its TLS
// configuration; HTTPS uses a copy that follows no redirect and keeps no cookie. A
// reply over maxReply bytes is a failure (ussd.delegateResponseBytes).
func NewHTTPS(endpoint string, client *http.Client, maxReply int64) (*HTTPS, error) {
	if client == nil {
		return nil, errors.New("delegate: no HTTP client")
	}
	if maxReply <= 0 {
		return nil, errors.New("delegate: no maximum reply size")
	}
	u, err := url.Parse(endpoint)
	if err != nil || u.Scheme != "https" || u.Host == "" || u.User != nil || u.Fragment != "" {
		return nil, errors.New("delegate: the endpoint is not an https URL without credentials")
	}
	own := *client
	own.Jar = nil
	// A redirect would send a sealed PIN and a number to an address nobody
	// registered. Its answer is taken as it is, which is a failure.
	own.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	return &HTTPS{endpoint: endpoint, client: &own, maxReply: maxReply}, nil
}

// Do posts a request. Identify is sent a second time when the connection failed
// before anything of a response arrived: it changes nothing at the institution. A
// PIN is sent once, because the institution may have counted the attempt.
func (h *HTTPS) Do(ctx context.Context, op string, request []byte) ([]byte, error) {
	reply, began, err := h.post(ctx, request)
	broke := func() bool { return err != nil && !began && ctx.Err() == nil && !timedOut(err) }
	if op == OpIdentify && broke() {
		reply, began, err = h.post(ctx, request)
	}
	switch {
	case err == nil:
		return reply, nil
	case broke():
		return nil, unanswered{explain(ctx, err)}
	default:
		return nil, explain(ctx, err)
	}
}

// unanswered is the failure of a call whose connection broke before anything of a
// response arrived.
type unanswered struct{ error }

func (u unanswered) Unwrap() error { return u.error }

// Unanswered reports whether a call failed because the connection broke before
// anything of a response arrived. The delegate may have received the request all the
// same, so only one that does no harm twice can be sent again.
func Unanswered(err error) bool {
	var u unanswered
	return errors.As(err, &u)
}

// post makes one attempt. began says that a response had started.
func (h *HTTPS) post(ctx context.Context, request []byte) (reply []byte, began bool, err error) {
	var first atomic.Bool
	trace := &httptrace.ClientTrace{GotFirstResponseByte: func() { first.Store(true) }}
	r, err := http.NewRequestWithContext(httptrace.WithClientTrace(ctx, trace), http.MethodPost, h.endpoint, bytes.NewReader(request))
	if err != nil {
		return nil, false, fmt.Errorf("delegate: build the request: %w", err)
	}
	r.Header.Set("Content-Type", "application/json")
	r.Header.Set("Accept", "application/json")
	r.Header.Set(VersionHeader, strconv.Itoa(Version))
	response, err := h.client.Do(r)
	if err != nil {
		return nil, first.Load(), err //nolint:wrapcheck // explain replaces it
	}
	defer func() { _ = response.Body.Close() }()
	if response.StatusCode != http.StatusOK {
		return nil, true, statusError(response.StatusCode)
	}
	reply, err = httpx.ReadAll(response.Body, h.maxReply)
	return reply, true, err //nolint:wrapcheck // explain replaces it
}

// statusError is a response that is no reply of the contract.
type statusError int

func (s statusError) Error() string { return "the HTTP status is " + strconv.Itoa(int(s)) }

func timedOut(err error) bool {
	var t interface{ Timeout() bool }
	return errors.As(err, &t) && t.Timeout()
}

// explain says why a call failed. Errors of net/http can quote what the other side
// sent, such as a malformed status line, so only kinds that cannot are passed on.
func explain(ctx context.Context, err error) error {
	var (
		status      statusError
		certificate *tls.CertificateVerificationError
		network     *net.OpError
	)
	switch {
	case errors.Is(ctx.Err(), context.Canceled):
		return fmt.Errorf("the call was given up: %w", context.Canceled)
	case ctx.Err() != nil, timedOut(err):
		return fmt.Errorf("the call ran out of time: %w", context.DeadlineExceeded)
	case errors.As(err, &status):
		return status
	case errors.Is(err, httpx.ErrTooLarge):
		return httpx.ErrTooLarge
	case errors.Is(err, httpx.ErrBlocked):
		return httpx.ErrBlocked
	case errors.As(err, &certificate):
		return certificate
	case errors.As(err, &network):
		return network
	default:
		return errors.New("the exchange broke off")
	}
}
