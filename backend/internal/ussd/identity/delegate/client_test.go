// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate_test

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

// What must never be printed.
const (
	number   = "+251911234567"
	goodPIN  = "73519"
	wrongPIN = "90462"
	userID   = "cust-8841"
	proofKey = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
)

var secrets = []string{number, "251911234567", goodPIN, wrongPIN, userID, "Abebe"}

// leaks reports whether text holds something secret, without printing it.
// maxReply is the default of ussd.delegateResponseBytes.
const maxReply = 64 << 10

func leaks(text string, more ...string) bool {
	for _, s := range append(more, secrets...) {
		if s != "" && strings.Contains(text, s) {
			return true
		}
	}
	return false
}

func start(t *testing.T, o delegatetest.Options) (*delegatetest.Server, *delegate.Client) {
	t.Helper()
	server, err := delegatetest.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	server.SetAccount(number, delegatetest.Account{
		PIN: goodPIN, UserID: userID, Locale: "am", User: map[string]any{"name": "Abebe", "tier": 2},
	})
	return server, client(t, server, 10*time.Second)
}

func client(t *testing.T, server *delegatetest.Server, timeout time.Duration) *delegate.Client {
	t.Helper()
	outbound, err := server.Client(timeout)
	if err != nil {
		t.Fatal(err)
	}
	transport, err := delegate.NewHTTPS(server.Endpoint(), outbound, maxReply)
	if err != nil {
		t.Fatal(err)
	}
	c, err := delegate.New(delegate.Config{Transport: transport, MaxTokenLifetime: 2 * time.Minute, MaxReplyBytes: maxReply})
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func caller(msisdn string) delegate.Caller {
	return delegate.Caller{
		App: "com.example.bank", Environment: "production", Channel: "ussd", Session: "s-1",
		MSISDN: msisdn, Locale: "en", Network: "63601",
	}
}

func seal(t *testing.T, server *delegatetest.Server, from delegate.Caller, pin string, summary []byte) pinenv.Envelope {
	t.Helper()
	b := pinenv.Binding{App: from.App, Environment: from.Environment, Session: from.Session}
	if _, err := rand.Read(b.Nonce[:]); err != nil {
		t.Fatal(err)
	}
	if summary != nil {
		b.SummaryHash = delegate.SummaryHash(summary)
	}
	e, err := pinenv.Seal([]byte(pin), server.PINKey(), delegatetest.PINKeyID, b, nil)
	if err != nil {
		t.Fatal(err)
	}
	return e
}

func failed(t *testing.T, name string, err error) {
	t.Helper()
	if code, ok := plxerr.CodeOf(err); !ok || code != plxerr.AuthDelegateFailed {
		t.Errorf("%s: the error is not AUTH_DELEGATE_FAILED", name)
	}
	if err != nil && leaks(err.Error()) {
		t.Errorf("%s: the error holds something secret", name)
	}
}

// Verifies: USSD-020, CHN-021.
func TestIdentify_USSD_020(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	ctx := t.Context()
	got, err := c.Identify(ctx, caller(number))
	if err != nil {
		t.Fatal(err)
	}
	if !got.Known || got.UserID != userID || got.Locale != "am" || got.Consent != delegate.ConsentUnknown ||
		string(got.User["name"]) != `"Abebe"` || string(got.User["tier"]) != "2" {
		t.Error("the customer is not the account's")
	}
	for _, granted := range []bool{true, false} {
		if err := c.SetConsent(ctx, caller(number), granted); err != nil {
			t.Fatal(err)
		}
		want := map[bool]delegate.Consent{true: delegate.ConsentGranted, false: delegate.ConsentRefused}[granted]
		if got, err = c.Identify(ctx, caller(number)); err != nil || got.Consent != want {
			t.Errorf("consent is %q after %v (%v)", got.Consent, granted, err)
		}
	}
	stranger, err := c.Identify(ctx, caller("+251900000000"))
	if err != nil || stranger.Known || stranger.UserID != "" || stranger.User != nil {
		t.Errorf("a stranger is known (%v)", err)
	}
	var request map[string]any
	if err := json.Unmarshal(server.Requests(delegate.OpIdentify)[0], &request); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{"v", "op", "id", "app", "environment", "channel", "session", "msisdn", "locale", "network"} {
		if request[name] == nil {
			t.Errorf("the request lacks %s", name)
		}
	}
	if len(request) != 10 {
		t.Errorf("the request has %d members, want 10", len(request))
	}
}

// Each outcome reaches the caller, the token only with ok.
//
// Verifies: USSD-020, USSD-021.
func TestVerifyOutcomes_USSD_020(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{MaxAttempts: 2})
	ctx := t.Context()
	server.SetAccount("+251900000001", delegatetest.Account{PIN: goodPIN, Outcome: delegate.Expired})
	server.SetAccount("+251900000002", delegatetest.Account{PIN: goodPIN, Outcome: delegate.Refused})
	for _, step := range []struct {
		number, pin string
		want        delegate.Outcome
	}{
		{number, wrongPIN, delegate.Wrong},
		{number, goodPIN, delegate.OK},
		{number, wrongPIN, delegate.Wrong},
		{number, wrongPIN, delegate.Locked},
		{number, goodPIN, delegate.Locked},
		{"+251900000001", goodPIN, delegate.Expired},
		{"+251900000002", goodPIN, delegate.Refused},
		{"+251900000003", goodPIN, delegate.Unregistered},
	} {
		from := caller(step.number)
		got, err := c.Verify(ctx, from, delegate.Verification{PIN: seal(t, server, from, step.pin, nil), ProofKey: proofKey})
		if err != nil {
			t.Fatal(err)
		}
		if got.Outcome != step.want {
			t.Errorf("got outcome %s, want %s", got.Outcome, step.want)
		}
		if (got.Token.Reveal() != "") != (step.want == delegate.OK) || got.Approval != nil {
			t.Errorf("%s: the token or the approval is out of place", step.want)
		}
		switch step.want {
		case delegate.OK:
			// The institution says five minutes, the caller two.
			if got.UserID != userID || got.Lifetime != 2*time.Minute || string(got.User["tier"]) != "2" {
				t.Error("ok: the user or the lifetime is wrong")
			}
			checkClaims(t, got.Token)
		case delegate.Wrong:
			if got.AttemptsLeft == nil || *got.AttemptsLeft != 1 {
				t.Error("wrong: the attempts left are not 1")
			}
		case delegate.Locked:
			if !got.UnlockAt.After(time.Now()) {
				t.Error("locked: no time of unlock")
			}
		default:
		}
	}
	for _, body := range server.Requests(delegate.OpVerify) {
		if bytes.Contains(body, []byte(goodPIN)) || bytes.Contains(body, []byte(wrongPIN)) {
			t.Error("a request holds a PIN in clear")
		}
	}
}

// The institution can bind the token because the request names key and session.
func checkClaims(t *testing.T, token delegate.Token) {
	t.Helper()
	parts := strings.Split(token.Reveal(), ".")
	if len(parts) != 3 {
		t.Fatal("the reference delegate's token is not a JWT")
	}
	payload, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		t.Fatal(err)
	}
	var claims struct {
		SID string `json:"sid"`
		CNF struct {
			JKT string `json:"jkt"`
		} `json:"cnf"`
	}
	if err := json.Unmarshal(payload, &claims); err != nil {
		t.Fatal(err)
	}
	if claims.SID != "s-1" || claims.CNF.JKT != proofKey {
		t.Error("the token is not bound to the session and the proof key")
	}
}

// The PIN and the summary are approved together, and the approval holds for nothing
// else.
//
// Verifies: USSD-027.
func TestTransaction_USSD_027(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	from := caller(number)
	shown := []byte(`{"amount":"250.00","payee":"Sara"}`)
	other := []byte(`{"amount":"950.00","payee":"Sara"}`)
	got, err := c.Verify(t.Context(), from, delegate.Verification{
		PIN: seal(t, server, from, goodPIN, shown), Transaction: &delegate.Transaction{ChallengeID: "ch-1", Summary: shown},
	})
	if err != nil {
		t.Fatal(err)
	}
	if got.Outcome != delegate.OK || got.Approval == nil || got.Approval.KeyID != delegatetest.ApprovalKeyID {
		t.Fatalf("outcome %s without a usable approval", got.Outcome)
	}
	if err := delegate.VerifyApproval(server.ApprovalKey(), "ch-1", delegate.SummaryHash(shown), *got.Approval); err != nil {
		t.Errorf("the approval does not verify: %v", err)
	}
	if err := delegate.VerifyApproval(server.ApprovalKey(), "ch-1", delegate.SummaryHash(other), *got.Approval); err == nil {
		t.Error("the approval covers another amount")
	}
	// A PIN sealed for one amount does not confirm another, nor a sign-in.
	for name, v := range map[string]delegate.Verification{
		"another amount": {PIN: seal(t, server, from, goodPIN, shown), Transaction: &delegate.Transaction{ChallengeID: "ch-2", Summary: other}},
		"a sign-in":      {PIN: seal(t, server, from, goodPIN, shown)},
	} {
		if got, err := c.Verify(t.Context(), from, v); err != nil || got.Outcome != delegate.Refused {
			t.Errorf("%s: outcome %s (%v), want refused", name, got.Outcome, err)
		}
	}
	// An institution that lets the person in without approving broke the contract.
	server.Script(delegate.OpVerify, delegatetest.Body(`{"v":1,"outcome":"ok","userId":"u","token":"t","expiresIn":60}`))
	_, err = c.Verify(t.Context(), from, delegate.Verification{
		PIN: seal(t, server, from, goodPIN, shown), Transaction: &delegate.Transaction{ChallengeID: "ch-3", Summary: shown},
	})
	failed(t, "no approval", err)
}

// Replies that break the contract are refused, without a word of what they said.
//
// Verifies: USSD-020.
func TestBadReplies_USSD_020(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	known := `{"v":1,"known":true,"userId":"` + userID + `"`
	for name, fault := range map[string]delegatetest.Fault{
		"huge":         delegatetest.Body(known + `,"user":{"name":"` + strings.Repeat("Abebe", maxReply/5) + `"}}`),
		"status":       delegatetest.Status(http.StatusInternalServerError, number),
		"no content":   delegatetest.Status(http.StatusNoContent, ""),
		"redirect":     delegatetest.Redirect(server.Endpoint() + "?to=" + userID),
		"not HTTP":     delegatetest.Raw("HTTP/1.1 " + userID + "\r\n\r\n"),
		"cut off":      delegatetest.Raw("HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n" + known),
		"broken chunk": delegatetest.Raw("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n" + userID + "\r\n"),
	} {
		before := len(server.Requests(delegate.OpIdentify))
		server.Script(delegate.OpIdentify, fault)
		got, err := c.Identify(t.Context(), caller(number))
		failed(t, name, err)
		if got.Known {
			t.Errorf("%s: something was taken from the reply", name)
		}
		if n := len(server.Requests(delegate.OpIdentify)) - before; n != 1 {
			t.Errorf("%s: %d requests, want 1: a response had begun", name, n)
		}
	}
}

// Only identify is repeated, once, and only when nothing had come back.
//
// Verifies: USSD-020, USSD-021.
func TestRetry_USSD_021(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	from := caller(number)
	ask := map[string]func() error{
		delegate.OpIdentify: func() error { _, err := c.Identify(t.Context(), from); return err },
		delegate.OpVerify: func() error {
			_, err := c.Verify(t.Context(), from, delegate.Verification{PIN: seal(t, server, from, goodPIN, nil)})
			return err
		},
		delegate.OpConsent: func() error { return c.SetConsent(t.Context(), from, true) },
	}
	for _, step := range []struct {
		op       string
		drops    int
		requests int
		ok       bool
	}{
		{delegate.OpIdentify, 1, 2, true},
		{delegate.OpIdentify, 2, 2, false},
		{delegate.OpVerify, 1, 1, false},
		{delegate.OpConsent, 1, 1, false},
	} {
		before := len(server.Requests(step.op))
		for range step.drops {
			server.Script(step.op, delegatetest.Drop())
		}
		err := ask[step.op]()
		if (err == nil) != step.ok {
			t.Errorf("%s after %d drops: got %v", step.op, step.drops, err)
		}
		if !step.ok {
			failed(t, step.op, err)
		}
		if n := len(server.Requests(step.op)) - before; n != step.requests {
			t.Errorf("%s after %d drops: %d requests, want %d", step.op, step.drops, n, step.requests)
		}
	}
	// The repeated request is the same one, so the institution can tell.
	sent := server.Requests(delegate.OpIdentify)
	if !bytes.Equal(sent[0], sent[1]) {
		t.Error("the repeated request differs")
	}
}

// Verifies: USSD-020.
func TestTimeLimits_USSD_020(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	server.Script(delegate.OpIdentify, delegatetest.Hang(), delegatetest.Hang(), delegatetest.Hang())

	ctx, cancel := context.WithTimeout(t.Context(), 100*time.Millisecond)
	defer cancel()
	_, err := c.Identify(ctx, caller(number))
	failed(t, "deadline", err)
	if !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("deadline: got %v", err)
	}

	// The client's own timeout ends a call as well, and is not repeated.
	_, err = client(t, server, 100*time.Millisecond).Identify(t.Context(), caller(number))
	failed(t, "timeout", err)
	if !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("timeout: got %v", err)
	}

	given, giveUp := context.WithCancel(t.Context())
	time.AfterFunc(50*time.Millisecond, giveUp)
	_, err = c.Identify(given, caller(number))
	failed(t, "given up", err)
	if !errors.Is(err, context.Canceled) {
		t.Errorf("given up: got %v", err)
	}
	if n := len(server.Requests(delegate.OpIdentify)); n > 3 {
		t.Errorf("%d requests, want at most 3", n)
	}
}

// A server nobody vouches for gets neither a number nor a PIN.
//
// Verifies: USSD-021.
func TestUntrustedServer_USSD_021(t *testing.T) {
	t.Parallel()
	server, _ := start(t, delegatetest.Options{})
	for name, outbound := range map[string]*http.Client{
		"unknown root": {Transport: &http.Transport{}},
		"unreachable":  {Transport: &http.Transport{}},
	} {
		endpoint := server.Endpoint()
		if name == "unreachable" {
			endpoint = "https://127.0.0.1:1/"
		}
		transport, err := delegate.NewHTTPS(endpoint, outbound, maxReply)
		if err != nil {
			t.Fatal(err)
		}
		c, err := delegate.New(delegate.Config{Transport: transport, MaxTokenLifetime: time.Minute, MaxReplyBytes: maxReply})
		if err != nil {
			t.Fatal(err)
		}
		from := caller(number)
		_, err = c.Verify(t.Context(), from, delegate.Verification{PIN: seal(t, server, from, goodPIN, nil)})
		failed(t, name, err)
	}
	if len(server.Requests(delegate.OpVerify)) != 0 {
		t.Error("a request reached the server")
	}
}

func TestConfiguration(t *testing.T) {
	t.Parallel()
	for _, endpoint := range []string{
		"", "http://bank.example/plux", "https://", "https://user:pw@bank.example/", "https://bank.example/#a", "https://bank .example",
	} {
		if _, err := delegate.NewHTTPS(endpoint, &http.Client{}, maxReply); err == nil {
			t.Errorf("endpoint %q was accepted", endpoint)
		}
	}
	if _, err := delegate.NewHTTPS("https://bank.example/plux", nil, maxReply); err == nil {
		t.Error("a transport without a client was accepted")
	}
	if _, err := delegate.New(delegate.Config{MaxTokenLifetime: time.Minute, MaxReplyBytes: maxReply}); err == nil {
		t.Error("a client without a transport was accepted")
	}
	if _, err := delegate.NewHTTPS("https://bank.example/plux", &http.Client{}, 0); err == nil {
		t.Error("a transport without a reply size was accepted")
	}
	if _, err := delegate.New(delegate.Config{Transport: function(nil), MaxTokenLifetime: time.Minute}); err == nil {
		t.Error("a client without a reply size was accepted")
	}
	if _, err := delegate.New(delegate.Config{Transport: function(nil), MaxReplyBytes: maxReply}); err == nil {
		t.Error("a client without a maximum lifetime was accepted")
	}
}

// function is the other transport, as a Plux Function would be.
type function func(op string, request []byte) ([]byte, error)

func (f function) Do(_ context.Context, op string, request []byte) ([]byte, error) {
	return f(op, request)
}

// The same messages work over any transport, and the size limit holds there too.
func TestFunctionTransport(t *testing.T) {
	t.Parallel()
	reply, fail := []byte(`{"v":1,"known":false}`), error(nil)
	c, err := delegate.New(delegate.Config{MaxTokenLifetime: time.Minute, MaxReplyBytes: maxReply, Transport: function(func(op string, request []byte) ([]byte, error) {
		if !bytes.Contains(request, []byte(`"op":"`+op+`"`)) {
			t.Error("the operation is not the request's")
		}
		return reply, fail
	})})
	if err != nil {
		t.Fatal(err)
	}
	if got, err := c.Identify(t.Context(), caller(number)); err != nil || got.Known {
		t.Errorf("a stranger: %v", err)
	}
	reply = append(bytes.Repeat([]byte{' '}, maxReply), reply...)
	_, err = c.Identify(t.Context(), caller(number))
	failed(t, "huge", err)
	fail = errors.New("the function trapped")
	_, err = c.Verify(t.Context(), caller(number), delegate.Verification{})
	failed(t, "trap", err)
	if !errors.Is(err, fail) {
		t.Error("the transport's reason is lost")
	}
}

// Verifies: SEC-092, USSD-021.
func TestNothingSecretIsPrinted_SEC_092(t *testing.T) {
	t.Parallel()
	server, c := start(t, delegatetest.Options{})
	from := caller(number)
	shown := []byte(`{"payee":"Abebe"}`)
	v := delegate.Verification{
		PIN: seal(t, server, from, goodPIN, shown), Transaction: &delegate.Transaction{ChallengeID: "ch", Summary: shown},
	}
	verified, err := c.Verify(t.Context(), from, v)
	if err != nil {
		t.Fatal(err)
	}
	identified, err := c.Identify(t.Context(), from)
	if err != nil {
		t.Fatal(err)
	}
	token := verified.Token.Reveal()
	if token == "" {
		t.Fatal("no token to look for")
	}
	hidden := struct{ token delegate.Token }{verified.Token}
	var log bytes.Buffer
	logger := slog.New(slog.NewJSONHandler(&log, nil))
	for name, value := range map[string]any{
		"caller": from, "verification": v, "transaction": *v.Transaction, "verified": verified, "identified": identified,
		"token": verified.Token, "a token in an unexported field": hidden, "pointer": &verified,
		"account":        delegatetest.Account{PIN: goodPIN, UserID: userID},
		"request":        delegate.WireRequest{MSISDN: number},
		"verify reply":   delegate.WireVerifyReply{Token: token, UserID: userID},
		"identify reply": delegate.WireIdentifyReply{UserID: userID},
		"wire transaction": delegate.WireTransaction{
			Summary: base64.RawURLEncoding.EncodeToString(shown),
		},
	} {
		for _, format := range []string{"%v", "%+v", "%#v", "%s", "%q"} {
			if leaks(fmt.Sprintf(format, value), token, base64.RawURLEncoding.EncodeToString(shown)) {
				t.Errorf("%s: %s prints something secret", name, format)
			}
		}
		if strings.Contains(name, "repl") || strings.Contains(name, "request") || strings.Contains(name, "wire") || name == "account" {
			continue
		}
		logger.Info("value", "value", value)
		text, err := json.Marshal(value)
		if err != nil {
			t.Fatal(err)
		}
		if leaks(string(text), token) {
			t.Errorf("%s: its JSON holds something secret", name)
		}
	}
	logger.Info("reply", "reply", delegate.WireVerifyReply{Token: token})
	if leaks(log.String(), token) {
		t.Error("the log holds something secret")
	}
	if (delegate.Token{}).Reveal() != "" {
		t.Error("the zero token is not empty")
	}
}
