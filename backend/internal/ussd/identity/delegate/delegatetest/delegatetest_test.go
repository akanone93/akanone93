// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegatetest

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

const number = "+251911234567"

func start(t *testing.T, o Options) *Server {
	t.Helper()
	s, err := New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(s.Close)
	s.SetAccount(number, Account{PIN: "73519", UserID: "u"})
	return s
}

func request(t *testing.T, s *Server, nonce byte, pin string) delegate.WireRequest {
	t.Helper()
	b := pinenv.Binding{App: "a", Environment: "e", Session: "s", Nonce: [pinenv.NonceSize]byte{nonce}}
	e, err := pinenv.Seal([]byte(pin), s.PINKey(), PINKeyID, b, nil)
	if err != nil {
		t.Fatal(err)
	}
	return delegate.WireRequest{
		V: delegate.Version, Op: delegate.OpVerify, App: "a", Environment: "e", Session: "s", MSISDN: number, PIN: &e,
	}
}

func outcome(t *testing.T, s *Server, r delegate.WireRequest) delegate.Outcome {
	t.Helper()
	reply, err := s.verify(r)
	if err != nil {
		t.Fatal(err)
	}
	return reply.Outcome
}

// An envelope is accepted once, and one that does not belong here costs no attempt.
//
// Verifies: USSD-021.
func TestReplay_USSD_021(t *testing.T) {
	t.Parallel()
	s := start(t, Options{MaxAttempts: 2})
	first := request(t, s, 1, "73519")
	if got := outcome(t, s, first); got != delegate.OK {
		t.Fatalf("got %s, want ok", got)
	}
	moved := request(t, s, 2, "73519")
	moved.Session = "another"
	otherKey := request(t, s, 3, "73519")
	otherKey.PIN.KeyID = "pin-0"
	noPIN := request(t, s, 4, "73519")
	noPIN.PIN = nil
	noChallenge := request(t, s, 5, "73519")
	noChallenge.Transaction = &delegate.WireTransaction{}
	for name, r := range map[string]delegate.WireRequest{
		"replayed": first, "another session": moved, "another key": otherKey, "no PIN": noPIN, "no challenge": noChallenge,
	} {
		for range 3 {
			if got := outcome(t, s, r); got != delegate.Refused {
				t.Errorf("%s: got %s, want refused", name, got)
			}
		}
	}
	if got := outcome(t, s, request(t, s, 6, "73519")); got != delegate.OK {
		t.Errorf("after the refusals: got %s, want ok", got)
	}
	s.SetAccount(number, Account{PIN: "73519", Outcome: delegate.Expired})
	if got := outcome(t, s, request(t, s, 7, "73519")); got != delegate.Expired {
		t.Errorf("a PIN to be changed: got %s, want expired", got)
	}
	stranger := request(t, s, 8, "73519")
	stranger.MSISDN = "+251900000000"
	if got := outcome(t, s, stranger); got != delegate.Unregistered {
		t.Errorf("a stranger: got %s, want unregistered", got)
	}
}

// The reference approves what it read itself, not the hash it was told.
//
// Verifies: USSD-027.
func TestApprovesWhatItRead_USSD_027(t *testing.T) {
	t.Parallel()
	s := start(t, Options{})
	b64 := base64.RawURLEncoding.EncodeToString
	shown, other := []byte(`{"amount":"1"}`), []byte(`{"amount":"9"}`)
	confirm := func(nonce byte, summary, hashed []byte) delegate.WireVerifyReply {
		b := pinenv.Binding{
			App: "a", Environment: "e", Session: "s", Nonce: [pinenv.NonceSize]byte{nonce}, SummaryHash: delegate.SummaryHash(hashed),
		}
		e, err := pinenv.Seal([]byte("73519"), s.PINKey(), PINKeyID, b, nil)
		if err != nil {
			t.Fatal(err)
		}
		reply, err := s.verify(delegate.WireRequest{
			App: "a", Environment: "e", Session: "s", MSISDN: number, PIN: &e, CNF: &delegate.WireCNF{JKT: "thumbprint"},
			Transaction: &delegate.WireTransaction{ChallengeID: "ch", Summary: b64(summary), SummaryHash: b64(delegate.SummaryHash(hashed))},
		})
		if err != nil {
			t.Fatal(err)
		}
		return reply
	}
	good := confirm(1, shown, shown)
	if good.Outcome != delegate.OK || good.Approval == nil {
		t.Fatalf("got %s, want ok with an approval", good.Outcome)
	}
	if err := delegate.VerifyApproval(s.ApprovalKey(), "ch", delegate.SummaryHash(shown), *good.Approval); err != nil {
		t.Error(err)
	}
	if forged := confirm(2, other, shown); forged.Outcome != delegate.Refused || forged.Approval != nil {
		t.Errorf("a summary with another's hash: got %s, want refused", forged.Outcome)
	}
}

func TestIdentifyKnowsAccounts(t *testing.T) {
	t.Parallel()
	s := start(t, Options{})
	if got := s.identify(delegate.WireRequest{MSISDN: number}); !got.Known || got.UserID != "u" {
		t.Error("the account is not known")
	}
	if got := s.identify(delegate.WireRequest{MSISDN: "+251900000000"}); got.Known || got.Consent != delegate.ConsentUnknown {
		t.Error("a stranger is known")
	}
}

func TestLockEnds(t *testing.T) {
	t.Parallel()
	now := time.Date(2026, 5, 1, 12, 0, 0, 0, time.UTC)
	s := start(t, Options{MaxAttempts: 1, LockFor: time.Minute, Now: func() time.Time { return now }})
	if got := outcome(t, s, request(t, s, 1, "00000")); got != delegate.Locked {
		t.Fatalf("got %s, want locked", got)
	}
	now = now.Add(59 * time.Second)
	if got := outcome(t, s, request(t, s, 2, "73519")); got != delegate.Locked {
		t.Errorf("before the end: got %s, want locked", got)
	}
	now = now.Add(time.Second)
	if got := outcome(t, s, request(t, s, 3, "73519")); got != delegate.OK {
		t.Errorf("after the end: got %s, want ok", got)
	}
}

// The endpoint speaks to a holder of the client certificate, in this version of the
// contract only.
//
// Verifies: USSD-021.
func TestEndpoint_USSD_021(t *testing.T) {
	t.Parallel()
	s := start(t, Options{})
	trusted, err := s.Client(10 * time.Second)
	if err != nil {
		t.Fatal(err)
	}
	config, err := httpx.ClientTLS(httpx.ClientTLSOptions{ServerName: "example.com", RootsPEM: s.RootPEM()})
	if err != nil {
		t.Fatal(err)
	}
	post := func(c *http.Client, version, body string) int {
		r, err := http.NewRequestWithContext(t.Context(), http.MethodPost, s.Endpoint(), strings.NewReader(body))
		if err != nil {
			t.Fatal(err)
		}
		r.Header.Set(delegate.VersionHeader, version)
		response, err := c.Do(r)
		if err != nil {
			return 0
		}
		_ = response.Body.Close()
		return response.StatusCode
	}
	identify := `{"v":1,"op":"identify","msisdn":"` + number + `"}`
	for _, c := range []struct {
		name          string
		client        *http.Client
		version, body string
		want          int
	}{
		{"good", trusted, "1", identify, http.StatusOK},
		{"a PIN is missing", trusted, "1", `{"v":1,"op":"verify"}`, http.StatusOK},
		{"consent", trusted, "1", `{"v":1,"op":"consent"}`, http.StatusOK},
		{"no certificate", &http.Client{Transport: &http.Transport{TLSClientConfig: config}}, "1", identify, 0},
		{"another header", trusted, "2", identify, http.StatusBadRequest},
		{"another version", trusted, "1", `{"v":2,"op":"identify"}`, http.StatusBadRequest},
		{"no JSON", trusted, "1", `{`, http.StatusBadRequest},
		{"another operation", trusted, "1", `{"v":1,"op":"transfer"}`, http.StatusBadRequest},
		{"too large", trusted, "1", strings.Repeat(" ", delegate.MaxReplyBytes+1), http.StatusRequestEntityTooLarge},
	} {
		if got := post(c.client, c.version, c.body); got != c.want {
			t.Errorf("%s: got status %d, want %d", c.name, got, c.want)
		}
	}
	if len(s.ClientCertificate().Certificate) != 1 || s.TokenKey() == nil {
		t.Error("the server does not show its certificate and token key")
	}
}

func TestFaultsRunOnce(t *testing.T) {
	t.Parallel()
	s := start(t, Options{})
	c, err := s.Client(10 * time.Second)
	if err != nil {
		t.Fatal(err)
	}
	transport, err := delegate.NewHTTPS(s.Endpoint(), c)
	if err != nil {
		t.Fatal(err)
	}
	body, err := json.Marshal(delegate.WireRequest{V: delegate.Version, Op: delegate.OpConsent, MSISDN: number, Granted: new(true)})
	if err != nil {
		t.Fatal(err)
	}
	s.Script(delegate.OpConsent, Status(http.StatusBadGateway, ""), Body(`{"v":1}`), Redirect("https://example.com/"),
		Raw("nonsense"), Drop(), Hang())
	for i, ok := range []bool{false, true, false, false, false, false} {
		ctx, cancel := t.Context(), context.CancelFunc(func() {})
		if i == 5 {
			// The caller gives up once the server holds the request.
			ctx, cancel = context.WithCancel(ctx)
			go func() {
				for len(s.Requests(delegate.OpConsent)) <= i {
					time.Sleep(time.Millisecond)
				}
				cancel()
			}()
		}
		_, err := transport.Do(ctx, delegate.OpConsent, body)
		cancel()
		if (err == nil) != ok {
			t.Errorf("fault %d: got %v", i, err)
		}
	}
	if s.Consent(number) != delegate.ConsentUnknown {
		t.Error("a fault changed the consent")
	}
	if _, err := transport.Do(t.Context(), delegate.OpConsent, body); err != nil || s.Consent(number) != delegate.ConsentGranted {
		t.Errorf("after the faults: %v", err)
	}
	if n := len(s.Requests(delegate.OpConsent)); n != 7 {
		t.Errorf("%d requests, want 7", n)
	}
	a := Account{PIN: "73519"}
	if strings.Contains(fmt.Sprintf("%v %+v %#v", a, a, a), a.PIN) {
		t.Error("an account prints its PIN")
	}
}
