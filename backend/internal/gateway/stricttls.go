// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package gateway

import (
	"crypto/tls"
	"crypto/x509"
	"net/url"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Limits of the strict settings of mutual TLS (SEC-035).
const (
	maxServerCAs        = 64 << 10
	maxServerNames      = 16
	maxCertificateHours = 24 * 366
)

// strict reports whether the upstream asks for more than a client
// certificate.
func (a Auth) strict() bool {
	return a.ServerCAs != "" || len(a.ServerNames) > 0 || a.MaxCertificateHours > 0
}

// validateStrict checks the strict settings of mutual TLS.
func (a Auth) validateStrict() error {
	if a.ServerCAs != "" && (len(a.ServerCAs) > maxServerCAs || !x509.NewCertPool().AppendCertsFromPEM([]byte(a.ServerCAs))) {
		return invalid("the certificate authorities of the upstream are not PEM certificates")
	}
	if len(a.ServerNames) > maxServerNames {
		return invalid("an upstream has at most %d expected names", maxServerNames)
	}
	for _, n := range a.ServerNames {
		if n == "" || len(n) > 512 || strings.ContainsAny(n, "* \t\r\n") {
			return invalid("an expected name of the upstream is one DNS name or URI, without a wildcard")
		}
	}
	if a.MaxCertificateHours < 0 || a.MaxCertificateHours > maxCertificateHours {
		return invalid("the longest life of a certificate is between 0 and %d hours", maxCertificateHours)
	}
	return nil
}

// apply puts the strict settings into the TLS configuration of a
// connection that presents own.
func (a Auth) apply(c *tls.Config, own tls.Certificate) error {
	c.MinVersion = tls.VersionTLS13
	if a.ServerCAs != "" {
		c.RootCAs = x509.NewCertPool()
		if !c.RootCAs.AppendCertsFromPEM([]byte(a.ServerCAs)) {
			return plxerr.New(plxerr.GatewayUpstreamFailed, "the certificate authorities of the upstream are not PEM certificates")
		}
	}
	if a.tooLong(own.Leaf) {
		return plxerr.New(plxerr.GatewayUpstreamFailed, "the client certificate for the upstream is valid for longer than %d hours", a.MaxCertificateHours)
	}
	// Go has checked the chain and the host's name before this. It runs for
	// a resumed connection too, unlike VerifyPeerCertificate.
	c.VerifyConnection = func(s tls.ConnectionState) error {
		leaf := s.PeerCertificates[0]
		if a.tooLong(leaf) {
			return plxerr.New(plxerr.GatewayUpstreamFailed, "the certificate of the upstream is valid for longer than %d hours", a.MaxCertificateHours)
		}
		if len(a.ServerNames) > 0 && !slices.ContainsFunc(a.ServerNames, func(n string) bool { return carries(leaf, n) }) {
			return plxerr.New(plxerr.GatewayUpstreamFailed, "the certificate of the upstream carries none of the expected names")
		}
		return nil
	}
	return nil
}

// tooLong reports whether a certificate lives longer than allowed.
func (a Auth) tooLong(c *x509.Certificate) bool {
	return a.MaxCertificateHours > 0 && c.NotAfter.Sub(c.NotBefore) > time.Duration(a.MaxCertificateHours)*time.Hour
}

// carries reports whether a certificate names exactly name, as a URI or a
// DNS name. A wildcard of the certificate does not count.
func carries(c *x509.Certificate, name string) bool {
	return slices.ContainsFunc(c.DNSNames, func(n string) bool { return strings.EqualFold(n, name) }) ||
		slices.ContainsFunc(c.URIs, func(u *url.URL) bool { return u.String() == name })
}
