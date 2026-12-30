// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package africastalking_test

import (
	"context"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"net/url"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/africastalking"
)

var secret = strings.Repeat("p", 32)

func config() adapter.Config {
	return adapter.Config{
		ID:       "at",
		Values:   map[string]string{},
		Secrets:  map[string]string{"pathSecret": secret},
		Networks: []netip.Prefix{netip.MustParsePrefix("192.0.2.0/24")},
	}
}

func post(h http.Handler, path string, form url.Values) *httptest.ResponseRecorder {
	r := httptest.NewRequestWithContext(context.Background(), http.MethodPost, path, strings.NewReader(form.Encode()))
	r.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}

type client struct{ h http.Handler }

func (client) Supports(adapter.EventKind) bool { return false }

func (c client) Do(t *testing.T, s adaptertest.Step) adapter.Reply {
	t.Helper()
	form := url.Values{
		"sessionId": {"ATUid_1"}, "serviceCode": {adaptertest.Code}, "phoneNumber": {adaptertest.MSISDN},
		"networkCode": {"63902"}, "text": {strings.Join(s.Replies, "*")},
	}
	if s.Unknown {
		form.Set("cost", "1")
	}
	w := post(c.h, "/at/"+secret, form)
	text, more := strings.CutPrefix(w.Body.String(), "CON ")
	if !more {
		var end bool
		if text, end = strings.CutPrefix(text, "END "); !end {
			t.Fatalf("status %d", w.Code)
		}
	}
	return adapter.Reply{Text: text, End: !more}
}

// Africa's Talking passes the contract of every adapter.
//
// Verifies: USSD-002, USSD-006.
func TestContract_USSD_006(t *testing.T) {
	t.Parallel()
	adaptertest.Run(t, func(t *testing.T, h adapter.Handler) (adapter.Adapter, adaptertest.Client) {
		a, err := africastalking.New(config(), africastalking.Options{})
		if err != nil {
			t.Fatal(err)
		}
		return a, client{a.HTTPHandler(h)}
	})
}

// A provider that signs nothing is let in by address and path secret only,
// and its delivery reports arrive on the same terms.
//
// Verifies: USSD-011.
func TestCallbacks_USSD_011(t *testing.T) {
	t.Parallel()
	a, err := africastalking.New(config(), africastalking.Options{})
	if err != nil {
		t.Fatal(err)
	}
	h := &adaptertest.Handler{}
	handler := a.HTTPHandler(h)
	for _, path := range []string{"/at", "/at/wrong-secret-wrong-secret", "/at/" + secret + "/x"} {
		if w := post(handler, path, url.Values{}); w.Code != http.StatusUnauthorized || w.Body.Len() != 0 {
			t.Errorf("%d for a path without the secret", w.Code)
		}
	}
	for status, want := range map[string]adapter.DeliveryState{
		"Success": adapter.DeliveryDelivered, "Buffered": adapter.DeliveryPending, "Failed": adapter.DeliveryFailed,
	} {
		w := post(handler, "/at/"+secret+"/delivery", url.Values{"id": {"ATXid_1"}, "status": {status}, "failureReason": {"r"}})
		got := h.Deliveries()
		if w.Code != http.StatusOK || got[len(got)-1].State != want || got[len(got)-1].ProviderID != "ATXid_1" {
			t.Errorf("%s: %d", status, w.Code)
		}
	}
	for _, form := range []url.Values{{"id": {"1"}, "status": {"Odd"}}, {"status": {"Success"}}} {
		if w := post(handler, "/at/"+secret+"/delivery", form); w.Code != http.StatusBadRequest {
			t.Errorf("accepted: %d", w.Code)
		}
	}
	h.Err = context.DeadlineExceeded
	if w := post(handler, "/at/"+secret+"/delivery", url.Values{"id": {"1"}, "status": {"Sent"}}); w.Code != http.StatusServiceUnavailable {
		t.Errorf("a lost report answered %d", w.Code)
	}
	short := config()
	short.Secrets["pathSecret"] = "short"
	if _, err := africastalking.New(short, africastalking.Options{}); err == nil {
		t.Error("a short path secret was accepted")
	}
	delete(short.Secrets, "pathSecret")
	if _, err := africastalking.New(short, africastalking.Options{}); err == nil {
		t.Error("no path secret was accepted")
	}
}

// SMS goes to the public API with the key in its header.
//
// Verifies: USSD-006.
func TestSendSMS_USSD_006(t *testing.T) {
	t.Parallel()
	ok := `{"SMSMessageData":{"Recipients":[{"statusCode":101,"messageId":"ATXid_9"}]}}`
	cases := map[string]struct {
		status int
		body   string
		id     string
	}{
		"sent":       {http.StatusCreated, ok, "ATXid_9"},
		"refused":    {http.StatusCreated, `{"SMSMessageData":{"Recipients":[{"statusCode":403}]}}`, ""},
		"nobody":     {http.StatusCreated, `{"SMSMessageData":{}}`, ""},
		"not json":   {http.StatusCreated, `no`, ""},
		"bad key":    {http.StatusUnauthorized, ``, ""},
		"huge reply": {http.StatusCreated, strings.Repeat(" ", 1<<20), ""},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				if r.URL.Path != "/version1/messaging" || r.Header.Get("apiKey") != "k" || r.PostFormValue("username") != "u" ||
					r.PostFormValue("to") != adaptertest.MSISDN || r.PostFormValue("from") != "PLUX" {
					t.Error("unexpected request")
				}
				w.WriteHeader(c.status)
				_, _ = w.Write([]byte(c.body))
			}))
			defer srv.Close()
			cfg := config()
			cfg.Values = map[string]string{"username": "u", "baseUrl": srv.URL + "/"}
			cfg.Secrets["apiKey"], cfg.Client = "k", srv.Client()
			a, err := africastalking.New(cfg, africastalking.Options{})
			if err != nil {
				t.Fatal(err)
			}
			id, err := a.SendSMS(context.Background(), adapter.SMS{MSISDN: adaptertest.MSISDN, Sender: "PLUX", Text: "hi"})
			if id != c.id || (err == nil) != (c.id != "") {
				t.Errorf("%q %v", id, err)
			}
			if err != nil && strings.Contains(err.Error(), adaptertest.MSISDN) {
				t.Error("the number is in the error")
			}
		})
	}
}

func TestSendSMS_unreachable(t *testing.T) {
	t.Parallel()
	for _, base := range []string{"http://127.0.0.1:1", "::bad"} {
		cfg := config()
		cfg.Values = map[string]string{"username": "u", "baseUrl": base}
		cfg.Secrets["apiKey"], cfg.Client = "k", http.DefaultClient
		a, err := africastalking.New(cfg, africastalking.Options{})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := a.SendSMS(context.Background(), adapter.SMS{}); err == nil {
			t.Errorf("sent to %s", base)
		}
	}
}

// A dial with extra digits arrives as the reply of a session nobody has seen:
// the event carries the code and everything typed, so that the handler can
// begin the session with it.
//
// Verifies: USSD-006, USSD-013.
func TestDialWithSubCode_USSD_013(t *testing.T) {
	t.Parallel()
	a, err := africastalking.New(config(), africastalking.Options{})
	if err != nil {
		t.Fatal(err)
	}
	h := &adaptertest.Handler{}
	w := post(a.HTTPHandler(h), "/at/"+secret, url.Values{
		"sessionId": {"ATUid_9"}, "serviceCode": {"*847#"}, "phoneNumber": {adaptertest.MSISDN}, "text": {"1*5"},
	})
	events := h.Events()
	if w.Code != http.StatusOK || len(events) != 1 {
		t.Fatalf("%d, %d events", w.Code, len(events))
	}
	e := events[0]
	if e.Kind != adapter.EventContinue || e.ShortCode != "847" || e.History != "1*5" || e.Text != "5" || e.Sequence != 2 {
		t.Errorf("kind %d, code %q, history %q, text %q, sequence %d", e.Kind, e.ShortCode, e.History, e.Text, e.Sequence)
	}
}
