// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package httpgw_test

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/hex"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"net/url"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

const key = "a-shared-secret"

var now = time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)

func config(values map[string]string) adapter.Config {
	return adapter.Config{
		ID: "gw", Values: values,
		Secrets:  map[string]string{"hmacSecret": key},
		Networks: []netip.Prefix{netip.MustParsePrefix("192.0.2.0/24")},
		Now:      func() time.Time { return now },
	}
}

func gateway(t testing.TB, id string, cfg adapter.Config) *httpgw.Gateway {
	t.Helper()
	p, err := profile.Lookup(id)
	if err != nil {
		t.Fatal(err)
	}
	g, err := httpgw.New(cfg, httpgw.Options{Profile: p})
	if err != nil {
		t.Fatal(err)
	}
	return g
}

func sign(r *http.Request, at time.Time, secret, data string) {
	stamp := strconv.FormatInt(at.Unix(), 10)
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write([]byte(stamp + "." + data))
	r.Header.Set("X-Timestamp", stamp)
	r.Header.Set("X-Signature", hex.EncodeToString(mac.Sum(nil)))
}

func request(path, body string) *http.Request {
	r := httptest.NewRequestWithContext(context.Background(), http.MethodPost, path, strings.NewReader(body))
	sign(r, now, key, body)
	return r
}

func serve(h http.Handler, r *http.Request) *httptest.ResponseRecorder {
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}

func message(kind, text string) string {
	body, _ := json.Marshal(map[string]any{
		"sessionId": "s1", "msisdn": "251911234567", "serviceCode": "*847*1*5#",
		"text": text, "type": kind, "network": "et", "sequence": 3,
	})
	return string(body)
}

type client struct{ h http.Handler }

func (client) Supports(adapter.EventKind) bool { return true }

func (c client) Do(t *testing.T, s adaptertest.Step) adapter.Reply {
	t.Helper()
	kinds := map[adapter.EventKind]string{
		adapter.EventBegin: "begin", adapter.EventContinue: "continue", adapter.EventEnd: "end", adapter.EventAbort: "abort",
	}
	text := ""
	if len(s.Replies) > 0 {
		text = s.Replies[len(s.Replies)-1]
	}
	body := map[string]any{"sessionId": "s1", "msisdn": adaptertest.MSISDN, "serviceCode": adaptertest.Code, "text": text, "type": kinds[s.Kind]}
	if s.Unknown {
		body["extra"] = map[string]any{"list": []any{1, true, map[string]any{}}, "none": nil, "yes": true}
	}
	data, err := json.Marshal(body)
	if err != nil {
		t.Fatal(err)
	}
	w := serve(c.h, request("/gw", string(data)))
	if w.Code != http.StatusOK {
		t.Fatalf("status %d", w.Code)
	}
	if w.Body.Len() == 0 {
		return adapter.Reply{}
	}
	var out struct{ Message, Action string }
	if err := json.Unmarshal(w.Body.Bytes(), &out); err != nil {
		t.Fatal(err)
	}
	return adapter.Reply{Text: out.Message, End: out.Action == "end"}
}

// The HTTP adapter passes the contract of every adapter.
//
// Verifies: USSD-002.
func TestContract_USSD_002(t *testing.T) {
	t.Parallel()
	adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		g := gateway(t, "http-generic", config(nil))
		return g, client{g.HTTPHandler(h)}
	})
}

// operator fills the fields of an operator's template.
func operator(format, reply string) map[string]string {
	return map[string]string{
		"requestFormat": format, "sessionField": "sid", "msisdnField": "from", "codeField": "code", "textField": "input",
		"firstRequest": "flag", "flagField": "new", "flagValue": "1", "textMode": "cumulative", "endPath": "end",
		"replyFormat": reply, "replyTextField": "msg", "replyActionField": "act", "continueValue": "more", "endValue": "stop",
		"continuePrefix": "C:", "endPrefix": "E:", "replyRoot": "res", "ucs2": "true", "charsGsm": "160", "responseMs": "900",
	}
}

// An operator's values turn the template into a mapping of each format.
//
// Verifies: USSD-004.
func TestFormats_USSD_004(t *testing.T) {
	t.Parallel()
	cases := map[string]struct {
		format, reply, request, want, contentType string
	}{
		"json": {
			"json", "json", `{"sid":"s","from":"0911234567","code":"*847*1#","input":"1*2","new":0}`,
			`{"act":"more","msg":"got 2"}`, "application/json",
		},
		"xml": {
			"xml", "xml", `<?xml version="1.0"?><req><sid>s</sid><from>+251911234567</from><input>1*2</input><new>0</new></req>`,
			"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<res><act>more</act><msg>got 2</msg></res>", "application/xml; charset=utf-8",
		},
		"form":  {"form", "form", "sid=s&from=251911234567&input=1*2&new=0", "act=more&msg=got+2", "application/x-www-form-urlencoded"},
		"query": {"query", "text", "sid=s&from=251911234567&input=1*2&new=0", "C:got 2", "text/plain; charset=utf-8"},
	}
	for name, c := range cases {
		for _, id := range []string{"ethio-telecom-http", "safaricom-et-http"} {
			t.Run(name+" "+id, func(t *testing.T) {
				t.Parallel()
				g := gateway(t, id, config(operator(c.format, c.reply)))
				h := &adaptertest.Handler{}
				r := request("/gw", c.request)
				if c.format == "query" {
					r = httptest.NewRequestWithContext(t.Context(), http.MethodGet, "/gw?"+c.request, nil)
					sign(r, now, key, c.request)
				}
				w := serve(g.HTTPHandler(h), r)
				if w.Code != http.StatusOK || w.Body.String() != c.want || w.Header().Get("Content-Type") != c.contentType {
					t.Fatalf("%d %q %s", w.Code, w.Body, w.Header().Get("Content-Type"))
				}
				e := h.Events()[0]
				if e.MSISDN != adaptertest.MSISDN || e.Text != "2" || e.Sequence != 2 || e.Kind != adapter.EventContinue {
					t.Errorf("event: %q %d %d", e.Text, e.Sequence, e.Kind)
				}
				l := g.Limits()
				if !g.Capabilities().Has(adapter.CapabilityUCS2) || l.CharsGSM7 != 160 || l.Response != 900*time.Millisecond {
					t.Errorf("limits: %+v", l)
				}
			})
		}
	}
}

// The first request and the end-of-session callback are told apart.
//
// Verifies: USSD-004.
func TestEvents_USSD_004(t *testing.T) {
	t.Parallel()
	g := gateway(t, "ethio-telecom-http", config(operator("form", "text")))
	h := &adaptertest.Handler{}
	handler := g.HTTPHandler(h)
	if w := serve(handler, request("/gw", "sid=s&from=251911234567&code=*847*1*5%23&new=1&input=")); w.Body.String() != "C:got *847*1*5#" {
		t.Fatalf("%q", w.Body)
	}
	if w := serve(handler, request("/gw/end", "sid=s")); w.Code != http.StatusOK || w.Body.Len() != 0 {
		t.Fatalf("%d", w.Code)
	}
	got := h.Events()
	if got[0].Kind != adapter.EventBegin || got[0].ShortCode != "847" || got[0].SubCode != "1*5" || got[1].Kind != adapter.EventEnd {
		t.Errorf("events: %d %q %q %d", got[0].Kind, got[0].ShortCode, got[0].SubCode, got[1].Kind)
	}
	generic := gateway(t, "http-generic", config(nil))
	h = &adaptertest.Handler{}
	serve(generic.HTTPHandler(h), request("/gw", message("", "")))
	serve(generic.HTTPHandler(h), request("/gw", message("", "4")))
	got = h.Events()
	if got[0].Kind != adapter.EventBegin || got[1].Kind != adapter.EventContinue || got[1].Sequence != 3 || got[1].Network != "et" {
		t.Errorf("without a type: %d %d", got[0].Kind, got[1].Kind)
	}
}

func TestRequests_refused(t *testing.T) {
	t.Parallel()
	good := message("begin", "")
	deepJSON := `{"a":` + strings.Repeat("[", 40) + strings.Repeat("]", 40) + `}`
	cases := map[string]struct{ format, body string }{
		"not json":         {"json", "no"},
		"a list":           {"json", "[]"},
		"trailing":         {"json", good + "{}"},
		"truncated":        {"json", `{"a":1`},
		"truncated list":   {"json", `{"a":[1`},
		"twice":            {"json", `{"sessionId":"a","sessionId":"b"}`},
		"deep json":        {"json", deepJSON},
		"deep objects":     {"json", strings.Repeat(`{"a":`, 40) + "1" + strings.Repeat("}", 40)},
		"no session":       {"json", `{"msisdn":"251911234567","type":"begin","text":""}`},
		"no number":        {"json", `{"sessionId":"s","msisdn":"hello","type":"begin"}`},
		"odd type":         {"json", message("odd", "")},
		"odd sequence":     {"json", `{"sessionId":"s","msisdn":"251911234567","sequence":"x"}`},
		"form twice":       {"form", "sid=a&sid=b"},
		"form escape":      {"form", "sid=%zz"},
		"xxe":              {"xml", `<!DOCTYPE r [<!ENTITY x SYSTEM "file:///etc/passwd">]><r><sid>&x;</sid></r>`},
		"billion laughs":   {"xml", `<!DOCTYPE r [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;&a;">]><r>&b;</r>`},
		"undeclared":       {"xml", `<r><sid>&x;</sid></r>`},
		"instruction":      {"xml", `<?php x?><r/>`},
		"deep xml":         {"xml", strings.Repeat("<a>", 40) + strings.Repeat("</a>", 40)},
		"wide xml":         {"xml", "<r>" + strings.Repeat("<a/>", 300) + "</r>"},
		"element twice":    {"xml", "<r><sid>a</sid><sid>b</sid></r>"},
		"two roots":        {"xml", "<r/><r/>"},
		"unclosed":         {"xml", "<r>"},
		"no element":       {"xml", " "},
		"other charset":    {"xml", `<?xml version="1.0" encoding="latin9"?><r/>`},
		"attribute only":   {"xml", `<r id="1"><a k="v"/></r>`},
		"nested xml paths": {"xml", `<r><a><b>1</b></a></r>`},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			id, values := "http-generic", map[string]string(nil)
			if c.format != "json" {
				id, values = "ethio-telecom-http", operator(c.format, "text")
			}
			h := &adaptertest.Handler{}
			w := serve(gateway(t, id, config(values)).HTTPHandler(h), request("/gw", c.body))
			if w.Code != http.StatusBadRequest || len(h.Events()) != 0 {
				t.Errorf("status %d", w.Code)
			}
		})
	}
}

// A request proves who sent it before anything of it is read.
//
// Verifies: USSD-011.
func TestAuthentication_USSD_011(t *testing.T) {
	t.Parallel()
	body := message("begin", "")
	cases := map[string]struct {
		change func(r *http.Request)
		want   int
	}{
		"signed":         {func(*http.Request) {}, http.StatusOK},
		"wrong secret":   {func(r *http.Request) { sign(r, now, "other", body) }, http.StatusUnauthorized},
		"old timestamp":  {func(r *http.Request) { sign(r, now.Add(-301*time.Second), key, body) }, http.StatusUnauthorized},
		"future":         {func(r *http.Request) { sign(r, now.Add(301*time.Second), key, body) }, http.StatusUnauthorized},
		"within window":  {func(r *http.Request) { sign(r, now.Add(-299*time.Second), key, body) }, http.StatusOK},
		"changed body":   {func(r *http.Request) { sign(r, now, key, body+" ") }, http.StatusUnauthorized},
		"no timestamp":   {func(r *http.Request) { r.Header.Del("X-Timestamp") }, http.StatusUnauthorized},
		"no hex":         {func(r *http.Request) { r.Header.Set("X-Signature", "zz") }, http.StatusUnauthorized},
		"wrong network":  {func(r *http.Request) { r.RemoteAddr = "198.51.100.1:5" }, http.StatusForbidden},
		"mapped address": {func(r *http.Request) { r.RemoteAddr = "[::ffff:192.0.2.7]:5" }, http.StatusOK},
		"no address":     {func(r *http.Request) { r.RemoteAddr = "pipe" }, http.StatusForbidden},
		"spoofed forward": {func(r *http.Request) {
			r.RemoteAddr = "198.51.100.1:5"
			r.Header.Set("X-Forwarded-For", "192.0.2.1")
			r.Header.Set("Forwarded", "for=192.0.2.1")
		}, http.StatusForbidden},
		"wrong method": {func(r *http.Request) { r.Method = http.MethodPut }, http.StatusMethodNotAllowed},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			h := &adaptertest.Handler{}
			r := request("/gw", body)
			c.change(r)
			w := serve(gateway(t, "http-generic", config(nil)).HTTPHandler(h), r)
			if w.Code != c.want || (c.want != http.StatusOK && (len(h.Events()) != 0 || w.Body.Len() != 0)) {
				t.Errorf("status %d", w.Code)
			}
		})
	}
}

// Every configured proof has to pass.
//
// Verifies: USSD-011.
func TestEveryProof_USSD_011(t *testing.T) {
	t.Parallel()
	cert := &x509.Certificate{Raw: []byte("certificate"), Subject: pkix.Name{CommonName: "gw.operator"}}
	sum := sha256.Sum256(cert.Raw)
	cfg := config(map[string]string{
		"clientCertFingerprint": strings.ToUpper(hex.EncodeToString(sum[:])), "clientCertSubject": "gw.operator", "basicUser": "u",
	})
	cfg.Secrets["bearerToken"] = "t"
	bearer := gateway(t, "http-generic", cfg).HTTPHandler(&adaptertest.Handler{})
	delete(cfg.Secrets, "bearerToken")
	cfg.Secrets["basicPassword"] = "p"
	basic := gateway(t, "http-generic", cfg).HTTPHandler(&adaptertest.Handler{})
	body := message("begin", "")
	with := func(c *x509.Certificate) *http.Request {
		r := request("/gw", body)
		if c != nil {
			r.TLS = &tls.ConnectionState{PeerCertificates: []*x509.Certificate{c}}
		}
		return r
	}
	r := with(cert)
	r.Header.Set("Authorization", "Bearer t")
	if w := serve(bearer, r); w.Code != http.StatusUnauthorized {
		t.Errorf("basic user without the password passed a bearer setup: %d", w.Code)
	}
	r = with(cert)
	r.SetBasicAuth("u", "p")
	if w := serve(basic, r); w.Code != http.StatusOK {
		t.Errorf("all proofs: %d", w.Code)
	}
	other := &x509.Certificate{Raw: []byte("other"), Subject: cert.Subject}
	for name, r := range map[string]*http.Request{"no certificate": with(nil), "another": with(other), "no basic": with(cert)} {
		if name != "no basic" {
			r.SetBasicAuth("u", "p")
		}
		if w := serve(basic, r); w.Code != http.StatusUnauthorized {
			t.Errorf("%s: %d", name, w.Code)
		}
	}
	subject := config(map[string]string{"clientCertSubject": "someone"})
	delete(subject.Secrets, "hmacSecret")
	if w := serve(gateway(t, "http-generic", subject).HTTPHandler(&adaptertest.Handler{}), with(cert)); w.Code != http.StatusUnauthorized {
		t.Errorf("another subject: %d", w.Code)
	}
	token := config(nil)
	token.Secrets["bearerToken"] = "t"
	handler := gateway(t, "http-generic", token).HTTPHandler(&adaptertest.Handler{})
	if w := serve(handler, request("/gw", body)); w.Code != http.StatusUnauthorized {
		t.Errorf("no token: %d", w.Code)
	}
	r = request("/gw", body)
	r.Header.Set("Authorization", "Bearer t")
	if w := serve(handler, r); w.Code != http.StatusOK {
		t.Errorf("token: %d", w.Code)
	}
}

func TestNew_refused(t *testing.T) {
	t.Parallel()
	p, err := profile.Lookup("ethio-telecom-http")
	if err != nil {
		t.Fatal(err)
	}
	generic, _ := profile.Lookup("http-generic")
	unproven := config(nil)
	unproven.Secrets = map[string]string{"bearerToken": "t"}
	if _, err := httpgw.New(unproven, httpgw.Options{Profile: generic}); err == nil {
		t.Error("a connection without a certificate or signature was accepted")
	}
	for name, change := range map[string]map[string]string{
		"unknown field": {"nope": "1"},
		"format":        {"requestFormat": "yaml"},
		"text mode":     {"textMode": "both"},
		"no first rule": {"firstRequest": "guess"},
		"reply format":  {"replyFormat": "soap"},
		"same markers":  {"endValue": "more"},
		"same prefixes": {"replyFormat": "text", "endPrefix": "C:"},
		"no root":       {"replyFormat": "xml", "replyRoot": ""},
	} {
		values := operator("json", "json")
		for k, v := range change {
			values[k] = v
		}
		if _, err := httpgw.New(config(values), httpgw.Options{Profile: p}); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
	sim, _ := profile.Lookup("simulator")
	if _, err := httpgw.New(config(nil), httpgw.Options{Profile: sim}); err == nil {
		t.Error("a profile without a mapping was accepted")
	}
}

type slow struct {
	adaptertest.Handler
	panics bool
}

func (s *slow) HandleUSSD(ctx context.Context, _ adapter.Event) (adapter.Reply, error) {
	if s.panics {
		panic("boom")
	}
	<-ctx.Done()
	return adapter.Reply{Text: "late"}, nil
}

// A failure or a passed deadline ends the session in the operator's own form.
//
// Verifies: USSD-004.
func TestFailure_USSD_004(t *testing.T) {
	t.Parallel()
	const want = `{"action":"end","message":"Service unavailable. Please try again later."}`
	for name, h := range map[string]adapter.Handler{
		"error":    &adaptertest.Handler{Err: errors.New("broken")},
		"deadline": &slow{},
		"panic":    &slow{panics: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			g := gateway(t, "http-generic", config(map[string]string{"responseMs": "20"}))
			if w := serve(g.HTTPHandler(h), request("/gw", message("begin", ""))); w.Body.String() != want {
				t.Errorf("%d %q", w.Code, w.Body)
			}
		})
	}
}

func TestBounds(t *testing.T) {
	t.Parallel()
	g := gateway(t, "http-generic", config(nil))
	handler := g.HTTPHandler(&adaptertest.Handler{})
	if w := serve(handler, request("/gw", strings.Repeat("a", 1<<20))); w.Code != http.StatusRequestEntityTooLarge {
		t.Errorf("huge body: %d", w.Code)
	}
	q := gateway(t, "ethio-telecom-http", config(operator("query", "text"))).HTTPHandler(&adaptertest.Handler{})
	long := "/gw?" + url.Values{"input": {strings.Repeat("1", 1<<15)}}.Encode()
	if w := serve(q, httptest.NewRequestWithContext(t.Context(), http.MethodGet, long, nil)); w.Code != http.StatusRequestEntityTooLarge {
		t.Errorf("huge query: %d", w.Code)
	}
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if g.Run(ctx, nil) != nil || g.Ready() != nil {
		t.Error("run")
	}
}

// No request body makes the parsers panic or accept what has no session.
func FuzzRequest(f *testing.F) {
	f.Add(0, message("begin", ""))
	f.Add(1, `<r><sid>s</sid><from>251911234567</from><input/><new>1</new></r>`)
	f.Add(2, "sid=s&from=251911234567&input=1*2")
	handlers := make([]http.Handler, 3)
	rec := &adaptertest.Handler{}
	handlers[0] = gateway(f, "http-generic", config(nil)).HTTPHandler(rec)
	for i, format := range []string{"xml", "form"} {
		handlers[i+1] = gateway(f, "ethio-telecom-http", config(operator(format, "text"))).HTTPHandler(rec)
	}
	f.Fuzz(func(t *testing.T, which int, body string) {
		w := serve(handlers[uint(which)%3], request("/gw", body))
		if w.Code != http.StatusOK && w.Code != http.StatusBadRequest && w.Code != http.StatusRequestEntityTooLarge {
			t.Errorf("status %d", w.Code)
		}
	})
}

// The Ethio Telecom profile passes the contract suite over HTTP, with the
// operator's values filled in; its SMPP half is in the smpp package.
//
// Verifies: USSD-007.
func TestContract_EthioTelecomHTTP_USSD_007(t *testing.T) {
	t.Parallel()
	operatorContract(t, "ethio-telecom-http")
}

// The Safaricom Ethiopia profile does so as well; its SMPP half is in the smpp
// package.
//
// Verifies: USSD-008.
func TestContract_SafaricomHTTP_USSD_008(t *testing.T) {
	t.Parallel()
	operatorContract(t, "safaricom-et-http")
}

func operatorContract(t *testing.T, id string) {
	t.Helper()
	values := map[string]string{
		"requestFormat": "json", "sessionField": "sessionId", "msisdnField": "msisdn", "codeField": "serviceCode",
		"textField": "text", "textMode": "last", "typeField": "type",
		"beginValue": "begin", "continueEventValue": "continue", "endEventValue": "end", "abortValue": "abort",
		"replyFormat": "json", "replyTextField": "message", "replyActionField": "action",
		"continueValue": "continue", "endValue": "end",
	}
	adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		g := gateway(t, id, config(values))
		return g, client{g.HTTPHandler(h)}
	})
}
