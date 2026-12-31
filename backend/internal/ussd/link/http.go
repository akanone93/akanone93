// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package link

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/url"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
)

// ContentType is that of both messages.
const ContentType = "application/json"

// Client is the gateway's side.
type Client struct {
	address string
	http    *http.Client
}

// NewClient returns a client of the role at an HTTPS address. The configuration
// holds the gateway's certificate and the root of the role's.
func NewClient(address string, conf *tls.Config, timeout time.Duration) (*Client, error) {
	u, err := url.Parse(address)
	if err != nil || u.Scheme != "https" || u.Host == "" || u.User != nil || u.RawQuery != "" {
		return nil, errors.New("link: the address of the ussd role is not an HTTPS address")
	}
	if conf == nil || conf.InsecureSkipVerify || conf.RootCAs == nil || len(conf.Certificates) == 0 && conf.GetClientCertificate == nil || timeout <= 0 {
		return nil, errors.New("link: the gateway needs a certificate of its own, the root of the role's and a time limit")
	}
	conf = conf.Clone()
	conf.MinVersion = tls.VersionTLS13
	// The role stands in the same network or on the same machine as often as not.
	client, err := httpx.NewClient(httpx.Options{
		Destination: httpx.KindUSSDRole, Policy: httpx.Policy{AllowPrivate: true, AllowLoopback: true}, Timeout: timeout, TLS: conf,
	})
	if err != nil {
		return nil, fmt.Errorf("link: %w", err)
	}
	client.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	return &Client{address: address, http: client}, nil
}

// Ask sends an event and returns the reply. The role tells a repeated event by
// its number, so one that met a broken connection is sent once more.
func (c *Client) Ask(ctx context.Context, e Event) (Reply, error) {
	body, err := json.Marshal(e)
	if err != nil {
		return Reply{}, fmt.Errorf("link: %w", err)
	}
	reply, err := c.ask(ctx, body)
	if errors.Is(err, errBroken) && ctx.Err() == nil {
		reply, err = c.ask(ctx, body)
	}
	return reply, err
}

// errBroken is a connection that ended before there was an answer. Its cause may
// name the address, which is no secret, and never the message.
var errBroken = errors.New("link: no answer of the ussd role")

func (c *Client) ask(ctx context.Context, body []byte) (Reply, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.address, bytes.NewReader(body))
	if err != nil {
		return Reply{}, fmt.Errorf("link: %w", err)
	}
	req.Header.Set("Content-Type", ContentType)
	res, err := c.http.Do(req)
	if err != nil {
		return Reply{}, fmt.Errorf("%w: %w", errBroken, err)
	}
	defer func() { _ = res.Body.Close() }()
	if res.StatusCode != http.StatusOK {
		return Reply{}, fmt.Errorf("link: the ussd role answered with the status %d", res.StatusCode)
	}
	var r Reply
	return r, Decode(res.Body, &r)
}
