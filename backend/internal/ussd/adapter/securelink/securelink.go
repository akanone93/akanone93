// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package securelink is the ussd role's side of an institution's own gateway
// (CR-0007, docs/reference/ussd-gateway.md §3): the adapter that takes its
// events and gives it what it needs to write a page with a secret itself.
//
// A connection of this kind proves itself with its client certificate and its
// address, like every connection that is called over HTTP (USSD-011). It can
// neither push nor send messages nor ask for a SIM swap.
package securelink

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"log/slog"
	"net/http"
	"net/netip"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
)

// CertificateValue is the setting that holds the SHA-256 of the gateway's
// client certificate in hexadecimal digits.
const CertificateValue = "clientCertSHA256"

// The settings that tie a challenge to one use and one application, where the
// application computes it again.
const (
	PurposeValue     = "confirmationPurpose"
	ApplicationValue = "confirmationApplication"
)

// Link is a connection to one gateway.
type Link struct {
	adapter.Unsupported

	id          string
	networks    []netip.Prefix
	certificate []byte
	logger      *slog.Logger
	now         func() time.Time
}

var _ adapter.Served = (*Link)(nil)

// New returns the connection. It refuses one that could not prove who calls.
func New(cfg adapter.Config) (*Link, error) {
	sum, err := hex.DecodeString(cfg.Values[CertificateValue])
	if err != nil || len(sum) != sha256.Size {
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the connection does not name the certificate of the gateway")
	}
	if len(cfg.Networks) == 0 {
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the connection names no network of the gateway")
	}
	l := &Link{id: cfg.ID, networks: cfg.Networks, certificate: sum, logger: cfg.Logger, now: cfg.Now}
	if l.logger == nil {
		l.logger = slog.New(slog.DiscardHandler)
	}
	if l.now == nil {
		l.now = time.Now
	}
	return l, nil
}

// Capabilities are those of the gateway.
func (*Link) Capabilities() adapter.Capability {
	return adapter.CapabilityUCS2 | adapter.CapabilitySecrets
}

// Limits keep the registry's: the gateway serves only operators that take whole
// pages.
func (*Link) Limits() adapter.Limits { return adapter.Limits{} }

// Run waits: the gateway calls.
func (*Link) Run(ctx context.Context, _ adapter.Handler) error {
	<-ctx.Done()
	return nil
}

// Ready is always true: nothing has to be opened first.
func (*Link) Ready() error { return nil }

// HTTPHandler answers the gateway's events.
func (l *Link) HTTPHandler(h adapter.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case !l.from(r) || !l.certified(r):
			w.WriteHeader(http.StatusUnauthorized)
			return
		case r.Method != http.MethodPost || r.Header.Get("Content-Type") != link.ContentType:
			w.WriteHeader(http.StatusBadRequest)
			return
		}
		var e link.Event
		if err := link.Decode(r.Body, &e); err != nil {
			w.WriteHeader(http.StatusBadRequest)
			return
		}
		reply, err := h.HandleUSSD(r.Context(), l.event(e))
		if err != nil {
			// The gateway has a neutral text of its own.
			code, _ := plxerr.CodeOf(err)
			l.logger.WarnContext(r.Context(), "an event of the gateway was not answered", "adapter", l.id, "code", code.String())
			w.WriteHeader(http.StatusServiceUnavailable)
			return
		}
		w.Header().Set("Content-Type", link.ContentType)
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(replyOf(reply))
	})
}

func (l *Link) event(e link.Event) adapter.Event {
	out := adapter.Event{
		Adapter: l.id, Session: e.Session, Sequence: e.Sequence, MSISDN: e.MSISDN,
		ShortCode: e.ShortCode, SubCode: e.SubCode, Text: e.Text, Network: e.Network, ReceivedAt: l.now(), Start: e.Start,
	}
	switch e.Kind {
	case link.Begin:
		out.Kind = adapter.EventBegin
	case link.Continue:
		out.Kind = adapter.EventContinue
	case link.Secret:
		out.Kind = adapter.EventContinue
		out.Sealed = &adapter.Sealed{Envelope: e.Sealed.Envelope, Statement: e.Sealed.Statement}
	case link.End:
		out.Kind = adapter.EventEnd
	case link.Abort:
		out.Kind = adapter.EventAbort
	}
	return out
}

func replyOf(r adapter.Reply) link.Reply {
	out := link.Reply{V: link.Version, Text: r.Text, End: r.End}
	if s := r.Secret; s != nil {
		out.Step = &link.Step{Content: s.Content, Language: s.Language, Release: s.Release, Challenge: s.Challenge, Nonce: s.Nonce, ID: s.ID}
	}
	return out
}

// from checks the connection's own peer address, never a header.
func (l *Link) from(r *http.Request) bool {
	peer, err := netip.ParseAddrPort(r.RemoteAddr)
	if err != nil {
		return false
	}
	addr := peer.Addr().Unmap().WithZone("")
	for _, n := range l.networks {
		if n.Contains(addr) {
			return true
		}
	}
	return false
}

func (l *Link) certified(r *http.Request) bool {
	if r.TLS == nil || len(r.TLS.PeerCertificates) == 0 {
		return false
	}
	sum := sha256.Sum256(r.TLS.PeerCertificates[0].Raw)
	return subtle.ConstantTimeCompare(sum[:], l.certificate) == 1
}
