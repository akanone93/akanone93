// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package link

import (
	"crypto/tls"
	"crypto/x509"
	"io"
	"net/http"
	"net/http/httptest"
	"sync/atomic"
	"testing"
	"time"
)

// role starts a stand-in of the ussd role that asks for a client certificate.
func role(t *testing.T, h http.HandlerFunc) (string, *tls.Config) {
	t.Helper()
	srv := httptest.NewUnstartedServer(h)
	srv.TLS = &tls.Config{MinVersion: tls.VersionTLS13, ClientAuth: tls.RequireAnyClientCert}
	srv.StartTLS()
	t.Cleanup(srv.Close)
	roots := x509.NewCertPool()
	roots.AddCert(srv.Certificate())
	return srv.URL, &tls.Config{MinVersion: tls.VersionTLS13, RootCAs: roots, Certificates: srv.TLS.Certificates}
}

func event() Event {
	return Event{V: Version, Kind: Continue, Session: "gws_0123456789abcdefghijkl", Sequence: 2, Text: "1", At: time.Now().UTC()}
}

// Verifies: USSD-021 — the gateway proves itself with its certificate and
// takes only an answer in the form of the reference.
func TestAsk_USSD_021(t *testing.T) {
	t.Parallel()
	var calls atomic.Int32
	address, conf := role(t, func(w http.ResponseWriter, r *http.Request) {
		var e Event
		if err := Decode(r.Body, &e); err != nil || len(r.TLS.PeerCertificates) == 0 || r.Header.Get("Content-Type") != ContentType {
			t.Errorf("the role got %v", err)
		}
		switch calls.Add(1) {
		case 1: // the connection breaks: the same event comes again
			c, _, err := w.(http.Hijacker).Hijack()
			if err != nil {
				t.Error(err)
				return
			}
			_ = c.Close()
		case 2:
			_, _ = io.WriteString(w, `{"v":1,"text":"Hello","end":false}`)
		case 3:
			w.WriteHeader(http.StatusServiceUnavailable)
		case 4:
			http.Redirect(w, r, "/elsewhere", http.StatusTemporaryRedirect)
		default:
			_, _ = io.WriteString(w, `{"v":1,"text":"Hello","end":false,"more":1}`)
		}
	})
	c, err := NewClient(address, conf, 5*time.Second)
	if err != nil {
		t.Fatal(err)
	}
	if r, err := c.Ask(t.Context(), event()); err != nil || r.Text != "Hello" {
		t.Fatalf("after a broken connection: %+v, %v", r, err)
	}
	for _, what := range []string{"a refusal", "a redirect", "another form"} {
		if r, err := c.Ask(t.Context(), event()); err == nil {
			t.Errorf("%s was taken: %+v", what, r)
		}
	}
	if n := calls.Load(); n != 5 {
		t.Errorf("%d calls, want 5: only a broken connection is tried again", n)
	}
}

// Verifies: USSD-021 — a client that could not prove itself or the role is
// not made.
func TestNewClientRefuses_USSD_021(t *testing.T) {
	t.Parallel()
	good, conf := role(t, func(http.ResponseWriter, *http.Request) {})
	with := func(f func(*tls.Config)) *tls.Config { c := conf.Clone(); f(c); return c }
	for name, c := range map[string]struct {
		address string
		conf    *tls.Config
		timeout time.Duration
	}{
		"plain HTTP":         {"http://role.example.com", conf, time.Second},
		"a user in it":       {"https://a:b@role.example.com", conf, time.Second},
		"no host":            {"https://", conf, time.Second},
		"no address":         {"https://role example\x7f", conf, time.Second},
		"no TLS":             {good, nil, time.Second},
		"no check":           {good, with(func(c *tls.Config) { c.InsecureSkipVerify = true }), time.Second},
		"no root":            {good, with(func(c *tls.Config) { c.RootCAs = nil }), time.Second},
		"no own certificate": {good, with(func(c *tls.Config) { c.Certificates = nil }), time.Second},
		"no time limit":      {good, conf, 0},
	} {
		if _, err := NewClient(c.address, c.conf, c.timeout); err == nil {
			t.Errorf("%s: a client was made", name)
		}
	}
}
