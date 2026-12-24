// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"time"

	"github.com/go-jose/go-jose/v4"
)

// Marker is the value of the "plux" key of a silent push; the host hands the
// payload of every message with the key to Plux.handleSilentPush, which
// recognises it.
const Marker = "control"

// Provider names the service that delivers to a token.
type Provider string

// The providers (Q22).
const (
	FCM  Provider = "fcm"
	APNs Provider = "apns"
)

// Message is what a push says. A silent one says that this app's control
// document has changed, and has no other content by design.
type Message struct {
	// AppID is the app's identifier.
	AppID string
	// Marker says what the message is; empty is the silent push.
	Marker string
	// Text is shown to the person; nil shows nothing.
	Text *Text
	// Until is when the message is of no more use; zero sets no end.
	Until time.Time
}

func (m Message) marker() string {
	if m.Marker == "" {
		return Marker
	}
	return m.Marker
}

// Sender delivers a message to one device token.
type Sender interface {
	Send(ctx context.Context, token string, m Message) error
}

var (
	// ErrTokenInvalid means the provider no longer knows the token; the
	// device uninstalled the app or the token was replaced. The token is
	// deleted.
	ErrTokenInvalid = errors.New("push: the token is no longer valid")
	// ErrTransient means a failure worth retrying: the provider or the
	// network is unavailable or throttling.
	ErrTransient = errors.New("push: a temporary failure")
	// ErrRejected means the provider refused the message for a reason a
	// retry will not change, such as a revoked credential.
	ErrRejected = errors.New("push: the provider rejected the message")
)

// maxResponse bounds how much of a provider's answer is read.
const maxResponse = 64 << 10

// statusError classifies an unsuccessful answer. The body is read only to
// name the provider's reason in the error; it never holds a secret.
func statusError(provider string, resp *http.Response) error {
	body, _ := io.ReadAll(io.LimitReader(resp.Body, maxResponse))
	if resp.StatusCode == http.StatusTooManyRequests || resp.StatusCode >= http.StatusInternalServerError {
		return fmt.Errorf("%w: %s answered %d", ErrTransient, provider, resp.StatusCode)
	}
	return fmt.Errorf("%w: %s answered %d: %s", ErrRejected, provider, resp.StatusCode, reason(body))
}

// compactJWT signs the claims, a value that marshals to a JSON object, and
// returns the compact serialisation of the token.
func compactJWT(signer jose.Signer, claims any) (string, error) {
	payload, err := json.Marshal(claims)
	if err != nil {
		return "", fmt.Errorf("push: marshal the claims: %w", err)
	}
	signed, err := signer.Sign(payload)
	if err != nil {
		return "", fmt.Errorf("push: sign the token: %w", err)
	}
	compact, err := signed.CompactSerialize()
	if err != nil {
		return "", fmt.Errorf("push: serialise the token: %w", err)
	}
	return compact, nil
}

// reason shortens a provider's error body for an error message.
func reason(body []byte) string {
	const most = 200
	if len(body) > most {
		body = body[:most]
	}
	return string(body)
}
