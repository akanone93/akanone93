// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package africastalking is the adapter of Africa's Talking: its USSD
// callbacks and delivery reports over httpgw, and SMS over its public API
// (USSD-006). It is written from the public documentation and has not been
// verified against the provider.
package africastalking

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/url"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// ProfileID is the name of the provider's profile.
const ProfileID = "africastalking"

// The provider's status codes of a message it took: processed, sent, queued.
const (
	statusProcessed = 100
	statusQueued    = 102
)

// Options are what the adapter needs besides its configuration.
type Options struct {
	// Limits are the registry's; the zero set means the defaults.
	Limits limits.Set
}

// Adapter is a configured connection to the provider.
type Adapter struct {
	*httpgw.Gateway

	client                    *http.Client
	baseURL, username, apiKey string
	maxBytes                  int64
}

var _ adapter.Served = (*Adapter)(nil)

// New returns the adapter. SMS needs a username, an API key and a client;
// without them the connection serves sessions only.
func New(cfg adapter.Config, opts Options) (*Adapter, error) {
	p, err := profile.Lookup(ProfileID)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	set := opts.Limits
	if set.IsZero() {
		set = limits.Defaults()
	}
	g, err := httpgw.New(cfg, httpgw.Options{Profile: p, Limits: set, PathSecret: cfg.Secrets["pathSecret"]})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return &Adapter{
		Gateway: g, client: cfg.Client,
		baseURL:  strings.TrimSuffix(p.Value(cfg.Values, "baseUrl"), "/"),
		username: cfg.Values["username"], apiKey: cfg.Secrets["apiKey"],
		maxBytes: set.Get(limits.UssdGatewayRequestBytes),
	}, nil
}

func (a *Adapter) sends() bool { return a.client != nil && a.username != "" && a.apiKey != "" }

// Capabilities are delivery reports, and SMS when it is configured.
func (a *Adapter) Capabilities() adapter.Capability {
	c := a.Gateway.Capabilities()
	if a.sends() {
		c |= adapter.CapabilitySMS
	}
	return c
}

// SendSMS posts one message and returns the provider's ID of it. No error
// holds the number, the text or the key.
func (a *Adapter) SendSMS(ctx context.Context, m adapter.SMS) (string, error) {
	if !a.sends() {
		return "", adapter.Missing("SMS") //nolint:wrapcheck // a domain error
	}
	form := url.Values{"username": {a.username}, "to": {m.MSISDN}, "message": {m.Text}}
	if m.Sender != "" {
		form.Set("from", m.Sender)
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, a.baseURL+"/version1/messaging", strings.NewReader(form.Encode()))
	if err != nil {
		return "", plxerr.New(plxerr.InvalidFormat, "the API base URL is not valid")
	}
	req.Header.Set("apiKey", a.apiKey)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	res, err := a.client.Do(req)
	if err != nil {
		return "", fmt.Errorf("africastalking.SendSMS: %w", err)
	}
	defer func() { _ = res.Body.Close() }()
	if res.StatusCode/100 != 2 {
		return "", fmt.Errorf("africastalking.SendSMS: the provider answered with status %d", res.StatusCode)
	}
	body, err := httpx.ReadAll(res.Body, a.maxBytes)
	if err != nil {
		return "", fmt.Errorf("africastalking.SendSMS: %w", err)
	}
	var answer struct {
		SMSMessageData struct {
			Recipients []struct {
				StatusCode int    `json:"statusCode"`
				MessageID  string `json:"messageId"`
			}
		}
	}
	if err := json.Unmarshal(body, &answer); err != nil {
		return "", fmt.Errorf("africastalking.SendSMS: the provider's answer is not the documented JSON")
	}
	got := answer.SMSMessageData.Recipients
	if len(got) != 1 {
		return "", fmt.Errorf("africastalking.SendSMS: the provider took no message")
	}
	if code := got[0].StatusCode; code < statusProcessed || code > statusQueued {
		return "", fmt.Errorf("africastalking.SendSMS: the provider refused the message with code %d", code)
	}
	return got[0].MessageID, nil
}
