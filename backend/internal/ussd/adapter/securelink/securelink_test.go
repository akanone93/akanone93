// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package securelink_test

import (
	"context"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/hex"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/securelink"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
)

var (
	certificate = &x509.Certificate{Raw: []byte("the gateway's certificate")}
	now         = time.Date(2026, 12, 31, 12, 0, 0, 0, time.UTC)
)

func config() adapter.Config {
	sum := sha256.Sum256(certificate.Raw)
	return adapter.Config{
		ID: "own", Networks: []netip.Prefix{netip.MustParsePrefix("10.1.0.0/16")},
		Values: map[string]string{securelink.CertificateValue: hex.EncodeToString(sum[:])},
		Now:    func() time.Time { return now },
	}
}

// answers takes every event and gives one reply.
type answers struct {
	adapter.Handler
	got   adapter.Event
	reply adapter.Reply
	err   error
}

func (a *answers) HandleUSSD(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	a.got = e
	return a.reply, a.err
}

const (
	common = `{"v":1,"session":"gws_0123456789abcdefghijkl","sequence":3,"at":"2026-12-31T11:59:59Z",`
	begin  = common + `"kind":"begin","msisdn":"+251911223344","shortCode":"847","subCode":"1","network":"et","start":"a.b.c"}`
	secret = common + `"kind":"secret","sealed":{"envelope":"{}","statement":"a.b.c"}}`
)

func call(t *testing.T, h adapter.Handler, body string, change func(*http.Request)) *httptest.ResponseRecorder {
	t.Helper()
	l, err := securelink.New(config())
	if err != nil {
		t.Fatal(err)
	}
	r := httptest.NewRequestWithContext(t.Context(), http.MethodPost, "https://ussd.example.com/", strings.NewReader(body))
	r.Header.Set("Content-Type", link.ContentType)
	r.RemoteAddr = "10.1.2.3:4000"
	r.TLS = &tls.ConnectionState{PeerCertificates: []*x509.Certificate{certificate}}
	if change != nil {
		change(r)
	}
	w := httptest.NewRecorder()
	l.HTTPHandler(h).ServeHTTP(w, r)
	return w
}

// Verifies: USSD-011, USSD-021 — only the gateway's own certificate from its
// own network is heard, and nothing else reaches a session.
func TestOnlyTheGatewayIsHeard_USSD_011(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		body   string
		change func(*http.Request)
		want   int
	}{
		"another network":     {begin, func(r *http.Request) { r.RemoteAddr = "10.2.2.3:4000" }, http.StatusUnauthorized},
		"no address":          {begin, func(r *http.Request) { r.RemoteAddr = "pipe" }, http.StatusUnauthorized},
		"a header's address":  {begin, func(r *http.Request) { r.RemoteAddr = "10.2.2.3:4000"; r.Header.Set("X-Forwarded-For", "10.1.2.3") }, http.StatusUnauthorized},
		"no TLS":              {begin, func(r *http.Request) { r.TLS = nil }, http.StatusUnauthorized},
		"no certificate":      {begin, func(r *http.Request) { r.TLS.PeerCertificates = nil }, http.StatusUnauthorized},
		"another certificate": {begin, func(r *http.Request) { r.TLS.PeerCertificates = []*x509.Certificate{{Raw: []byte("x")}} }, http.StatusUnauthorized},
		"another method":      {begin, func(r *http.Request) { r.Method = http.MethodPut }, http.StatusBadRequest},
		"another type":        {begin, func(r *http.Request) { r.Header.Set("Content-Type", "text/plain") }, http.StatusBadRequest},
		"another form":        {`{}`, nil, http.StatusBadRequest},
	} {
		h := &answers{}
		if w := call(t, h, c.body, c.change); w.Code != c.want || h.got.Session != "" {
			t.Errorf("%s: status %d, want %d; the session got %+v", name, w.Code, c.want, h.got)
		}
	}
	h := &answers{err: plxerr.New(plxerr.GatewayNotAuthenticated, "no")}
	if w := call(t, h, begin, nil); w.Code != http.StatusServiceUnavailable || w.Body.Len() != 0 {
		t.Errorf("an event that failed: status %d with %q", w.Code, w.Body)
	}
}

// Verifies: USSD-021 — each event reaches the session as what it is, a secret
// only sealed, and the page goes back with what the gateway needs to write it.
func TestEventsAndReplies_USSD_021(t *testing.T) {
	t.Parallel()
	for body, want := range map[string]adapter.EventKind{
		begin:                                    adapter.EventBegin,
		common + `"kind":"continue","text":"1"}`: adapter.EventContinue,
		secret:                                   adapter.EventContinue,
		common + `"kind":"end"}`:                 adapter.EventEnd,
		common + `"kind":"abort"}`:               adapter.EventAbort,
	} {
		h := &answers{reply: adapter.Reply{Text: "Hello", End: true}}
		w := call(t, h, body, nil)
		if w.Code != http.StatusOK || h.got.Kind != want || h.got.Adapter != "own" || h.got.Sequence != 3 || !h.got.ReceivedAt.Equal(now) {
			t.Errorf("%s: status %d, event %+v", body, w.Code, h.got)
		}
		if (h.got.Sealed != nil) != (body == secret) || body == secret && h.got.Text != "" {
			t.Errorf("%s: sealed %v", body, h.got.Sealed)
		}
		var r link.Reply
		if err := json.Unmarshal(w.Body.Bytes(), &r); err != nil || r.Text != "Hello" || !r.End || r.Step != nil || w.Header().Get("Cache-Control") != "no-store" {
			t.Errorf("%s: reply %q, %v", body, w.Body, err)
		}
	}
	page := &adapter.SecretPage{Content: "{}", Language: "en", Release: "sha256:00", Challenge: "c", Nonce: "n", ID: "i"}
	var r link.Reply
	if err := link.Decode(call(t, &answers{reply: adapter.Reply{Text: "Enter", Secret: page}}, begin, nil).Body, &r); err != nil {
		t.Fatal(err)
	}
	if want := (link.Step{Content: "{}", Language: "en", Release: "sha256:00", Challenge: "c", Nonce: "n", ID: "i"}); r.Step == nil || *r.Step != want {
		t.Errorf("the step is %+v", r.Step)
	}
}

// Verifies: USSD-021 — a connection that names no certificate or no network
// is refused, and one that is made says what it can do.
func TestNew_USSD_021(t *testing.T) {
	t.Parallel()
	for name, change := range map[string]func(*adapter.Config){
		"no certificate":    func(c *adapter.Config) { c.Values = nil },
		"half a digest":     func(c *adapter.Config) { c.Values = map[string]string{securelink.CertificateValue: "00ff"} },
		"no hexadecimal":    func(c *adapter.Config) { c.Values = map[string]string{securelink.CertificateValue: "zz"} },
		"no network at all": func(c *adapter.Config) { c.Networks = nil },
	} {
		cfg := config()
		change(&cfg)
		_, err := securelink.New(cfg)
		if code, _ := plxerr.CodeOf(err); code != plxerr.GatewayNotAuthenticated {
			t.Errorf("%s: %v", name, err)
		}
	}
	cfg := config()
	cfg.Now = nil
	l, err := securelink.New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	if l.Ready() != nil || l.Limits() != (adapter.Limits{}) || l.Capabilities()&adapter.CapabilitySecrets == 0 || l.Capabilities()&adapter.CapabilityPush != 0 {
		t.Error("the connection says it can do something else")
	}
	ctx, cancel := context.WithCancel(t.Context())
	cancel()
	if err := l.Run(ctx, nil); err != nil {
		t.Error(err)
	}
}
