// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway

import (
	"bytes"
	"context"
	"crypto/sha256"
	"crypto/x509"
	"io"
	"net/http"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// envelopeBytes is the room a message needs beyond the body it carries: the
// person's token, the headers and the framing.
const envelopeBytes = 1 << 20

// MessageBytes is the largest message of the service in either direction: the
// largest body one of its calls carries, with room for the envelope.
func MessageBytes(set limits.Set) int64 {
	return min(max(
		set.Get(limits.GatewayRequestBytes), set.Get(limits.GatewayResponseBytes),
		set.Get(limits.FunctionInputSize), set.Get(limits.FunctionOutputSize),
		set.Get(limits.UssdDelegateResponseBytes), set.Get(limits.UserDataDelegateResponseBytes),
	)+envelopeBytes, 1<<31-1)
}

// received is what the listener knows of a request and a handler of the
// service cannot see: the certificate of the connection and the hash of the
// message as it was sent.
type received struct {
	certificate *x509.Certificate
	hash        [sha256.Size]byte
	// unread says that the message was not read whole, because it is too large
	// or the connection broke.
	unread bool
}

// receivedKey is the context key of received. It is not exported, so nothing
// outside this package can name a certificate.
type receivedKey struct{}

// Mutual returns the path of the service and its handler for a listener that
// requires and verifies client certificates (SEC-043). A connection without
// one is refused as an unknown runtime is.
func (h *Handler) Mutual() (string, http.Handler) {
	return h.path, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var cert *x509.Certificate
		if r.TLS != nil && len(r.TLS.PeerCertificates) > 0 {
			cert = r.TLS.PeerCertificates[0]
		}
		h.receive(w, r, cert)
	})
}

// InProcess returns a handler for the runtime of a process that runs the
// gateway or the api role too. There is no connection between them that could
// carry the certificate, so the process names the one its runtime is
// configured with. It must not be served on a listener. Everything else is
// checked as for any other runtime.
func (h *Handler) InProcess(cert *x509.Certificate) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { h.receive(w, r, cert) })
}

// receive reads the message to hash it and hands it on. Without a certificate
// nothing is read: the call is refused whatever it says.
func (h *Handler) receive(w http.ResponseWriter, r *http.Request, cert *x509.Certificate) {
	in := received{certificate: cert}
	var body []byte
	if cert != nil {
		var err error
		if body, err = httpx.ReadAll(r.Body, h.most); err != nil {
			in.unread, body = true, nil
		} else {
			in.hash = sha256.Sum256(body)
		}
	}
	r = r.WithContext(context.WithValue(r.Context(), receivedKey{}, in))
	r.Body, r.ContentLength = io.NopCloser(bytes.NewReader(body)), int64(len(body))
	h.rpc.ServeHTTP(w, r)
}
