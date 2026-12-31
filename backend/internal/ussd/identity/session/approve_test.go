// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// Verifies: USSD-025, USSD-021.
func TestApprove_USSD_025(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	// VerifyApproval reads the real clock, so this institution lives in the present.
	w.clock.at = time.Now()
	i := w.begin("s-1")
	transfer := pay("100.00")
	got, err := i.Approve(t.Context(), transfer, goodPIN)
	expect(t, "approve", err, 0)
	var signed delegate.WireApproval
	if err := json.Unmarshal(got.Signature, &signed); err != nil {
		t.Fatal(err)
	}
	if err := delegate.VerifyApproval(w.server.ApprovalKey(), got.ChallengeID, delegate.SummaryHash(transfer.Summary), signed); err != nil {
		t.Errorf("the approval is not the institution's over what was shown: %v", err)
	}
	if token, err := i.Token(); err != nil || token.Reveal() == "" {
		t.Error("the PIN of a transaction gave no token for its call")
	}
	if want := []string{"pin_verified transfers.pay", "sensitive_action_approved transfers.pay: challenge ch-1"}; !slices.Equal(w.auditor.events(), want) {
		t.Errorf("recorded %q, want %q", w.auditor.events(), want)
	}
}

// Verifies: USSD-024.
func TestSIMSwapRule_USSD_024(t *testing.T) {
	t.Parallel()
	const window = 24 * time.Hour
	at := time.Date(2026, 12, 23, 9, 30, 0, 0, time.UTC)
	known := func(ago time.Duration) adapter.SIMSwap { return adapter.SIMSwap{Known: true, SwappedAt: at.Add(-ago)} }
	accepting := session.Exception{ID: "ex-1", Channel: "ussd", Factors: []session.Factor{session.FactorSIM, session.FactorPIN}, AcceptUnknownSIM: true, ExpiresAt: at.Add(time.Hour)}
	plain := accepting
	plain.AcceptUnknownSIM = false
	for _, c := range []struct {
		name       string
		swap       adapter.SIMSwap
		err        error
		unknown    string
		amount     string
		reduced    string
		exceptions []session.Exception
		want       plxerr.Code
	}{
		{name: "never swapped", swap: adapter.SIMSwap{Known: true}, unknown: "deny"},
		{name: "swapped long ago", swap: known(window), unknown: "deny"},
		{name: "a second inside the window", swap: known(window - time.Second), unknown: "allow", want: plxerr.SIMRecentlySwapped},
		{name: "an operator whose clock runs ahead", swap: known(-time.Minute), unknown: "allow", want: plxerr.SIMRecentlySwapped},
		{name: "an exception does not help against a swap", swap: known(time.Hour), unknown: "deny", exceptions: []session.Exception{accepting}, want: plxerr.SIMRecentlySwapped},

		{name: "unknown and allowed", unknown: "allow"},
		{name: "the adapter cannot ask, allowed", err: adapter.Missing("SIM-swap queries"), unknown: "allow"},
		{name: "unknown within the reduced limit", unknown: "limits", reduced: "100.00"},
		{name: "unknown over the reduced limit", unknown: "limits", reduced: "99.99", want: plxerr.RiskLimitExceeded},
		{name: "unknown without a reduced limit", unknown: "limits", want: plxerr.SIMSwapUnknown},
		{name: "known needs no reduced limit", swap: adapter.SIMSwap{Known: true}, unknown: "limits"},
		{name: "unknown and refused", unknown: "deny", reduced: "100.00", want: plxerr.SIMSwapUnknown},
		{name: "the adapter cannot ask, refused", err: errors.New(number), unknown: "deny", want: plxerr.SIMSwapUnknown},
		{name: "an exception that accepts it", unknown: "deny", exceptions: []session.Exception{plain, accepting}},
		{name: "one that does not", unknown: "deny", exceptions: []session.Exception{plain}, want: plxerr.SIMSwapUnknown},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, delegatetest.Options{}).with(values{settings.UssdSimSwapUnknown: settings.TextValue(c.unknown)})
			w.operator.swap, w.operator.err = c.swap, c.err
			w.registry.exceptions = c.exceptions
			w.registry.limits[0].MaxAmountUnverifiedSIM = c.reduced
			_, err := w.begin("s-1").Approve(t.Context(), pay("100"), goodPIN)
			expect(t, c.name, err, c.want)
			if asked := w.verifications() == 1; asked != (c.want == 0) {
				t.Error("a refused action still sent the PIN, or an allowed one did not")
			}
			if c.want != 0 && !slices.Equal(w.auditor.events(), []string{"sensitive_action_refused transfers.pay: " + c.want.String()}) {
				t.Errorf("recorded %q", w.auditor.events())
			}
			if leaks(w.logs.String()) {
				t.Error("the log holds something secret")
			}
		})
	}
}

// Verifies: USSD-024.
func TestSIMSwapIsAskedOnce_USSD_024(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	i := w.begin("s-1")
	w.operator.err = errors.New("away")
	_, err := i.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "unknown is allowed", err, 0)
	if slices.Contains(i.Factors(), session.FactorSIM) {
		t.Error("an unknown answer is stated as a factor")
	}
	w.operator.err = nil
	_, err = i.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "asked again after a failure", err, 0)
	sealed, err := i.State()
	expect(t, "state", err, 0)
	next := w.begin("s-1")
	expect(t, "the next step", next.Restore(sealed), 0)
	_, err = next.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "with the kept answer", err, 0)
	if w.operator.asked != 2 {
		t.Errorf("the operator was asked %d times, want 2", w.operator.asked)
	}
	if got := next.Factors(); !slices.Equal(got, []session.Factor{session.FactorSIM, session.FactorPIN}) {
		t.Errorf("the factors are %v", got)
	}
}

// Verifies: USSD-025.
func TestRiskLimits_USSD_025(t *testing.T) {
	t.Parallel()
	limit := func(change func(*session.RiskLimit)) []session.RiskLimit {
		l := session.RiskLimit{DataSource: "transfers", Operation: "pay", Currency: "ETB", MaxAmount: "5000.00", PerDay: 3}
		change(&l)
		return []session.RiskLimit{l}
	}
	same := limit(func(*session.RiskLimit) {})
	for _, c := range []struct {
		name    string
		limits  []session.RiskLimit
		summary string
		inApp   session.InApp
		always  bool
		want    plxerr.Code
		detail  string
	}{
		{name: "at the limit", limits: same, summary: `{"amount":"5000","currency":"ETB"}`},
		{name: "one hundredth over", limits: same, summary: `{"amount":"5000.01","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		// As binary fractions both would be 9007199254740992.
		{name: "exact beyond a double", limits: limit(func(l *session.RiskLimit) { l.MaxAmount = "9007199254740992" }), summary: `{"amount":"9007199254740993","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		{name: "negative", limits: same, summary: `{"amount":"-1","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		{name: "an exponent", limits: same, summary: `{"amount":"1e9","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		{name: "no amount", limits: same, summary: `{"currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		{name: "a number in place of a text", limits: same, summary: `{"amount":1,"currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "amount"},
		{name: "another currency", limits: same, summary: `{"amount":"1","currency":"USD"}`, want: plxerr.RiskLimitExceeded, detail: "currency"},
		{name: "the app did not opt in", summary: `{"amount":"1","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "operation"},
		{name: "another operation is opted in", limits: limit(func(l *session.RiskLimit) { l.Operation = "topUp" }), summary: `{"amount":"1","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "operation"},
		{name: "never in a day", limits: limit(func(l *session.RiskLimit) { l.PerDay = 0 }), summary: `{"amount":"1","currency":"ETB"}`, want: plxerr.RiskLimitExceeded, detail: "day"},
		{name: "in the app, which there is none of", limits: limit(func(l *session.RiskLimit) { l.InAppApproval = true }), summary: `{"amount":"1","currency":"ETB"}`, want: plxerr.ExceptionFactorsMissing},
		{name: "in the app, not approved", limits: limit(func(l *session.RiskLimit) { l.InAppApproval = true }), summary: `{"amount":"1","currency":"ETB"}`, inApp: inApp{}, want: plxerr.ExceptionFactorsMissing},
		{name: "in the app, approved", limits: limit(func(l *session.RiskLimit) { l.InAppApproval = true }), summary: `{"amount":"1","currency":"ETB"}`, inApp: inApp{ok: true}},
		{name: "in the app, always", limits: same, summary: `{"amount":"1","currency":"ETB"}`, always: true, want: plxerr.ExceptionFactorsMissing},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, delegatetest.Options{})
			w.registry.limits, w.deps.InApp = c.limits, c.inApp
			if c.always {
				w.with(values{settings.UssdInAppApproval: settings.TextValue("required")})
			}
			i := w.begin("s-1")
			_, err := i.Approve(t.Context(), textrt.Transaction{DataSource: "transfers", Operation: "pay", Summary: []byte(c.summary)}, goodPIN)
			if e := expect(t, c.name, err, c.want); e != nil && e[session.DetailLimit] != c.detail {
				t.Errorf("the limit is %q, want %q", e[session.DetailLimit], c.detail)
			}
			if (w.verifications() == 1) != (c.want == 0) {
				t.Error("a refused action still sent the PIN, or an allowed one did not")
			}
			if c.inApp == (inApp{ok: true}) && !slices.Contains(i.Factors(), session.FactorInApp) {
				t.Error("the approval in the app is not a factor")
			}
		})
	}
}

// Verifies: USSD-025.
func TestActionsPerDay_USSD_025(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{MaxAttempts: 100})
	do := func(name, pin string, want plxerr.Code) (*session.Identity, string) {
		t.Helper()
		i := w.begin("s-" + name)
		got, err := i.Approve(t.Context(), pay("1"), pin)
		expect(t, name, err, want)
		return i, got.ChallengeID
	}
	do("one", goodPIN, 0)
	do("a wrong PIN is no action", wrongPIN, plxerr.PINRejected)
	w.server.Script(delegate.OpVerify, delegatetest.Status(500, ""))
	do("nor is one without an answer", goodPIN, plxerr.AuthDelegateFailed)
	w.challenges.none = true
	do("nor one without a challenge", goodPIN, plxerr.USSDApprovalInvalid)
	w.challenges.none = false
	do("two", goodPIN, 0)
	last, challenge := do("three", goodPIN, 0)
	do("four", goodPIN, plxerr.RiskLimitExceeded)

	// The gateway refused the third call, so it did not happen; once.
	for range 2 {
		expect(t, "withdraw", last.Withdraw(t.Context(), challenge), 0)
	}
	if w.auditor.count(session.EventActionWithdrawn) != 1 {
		t.Error("the withdrawal was not recorded once")
	}
	last, challenge = do("three again", goodPIN, 0)
	do("four again", goodPIN, plxerr.RiskLimitExceeded)

	// The day is the UTC day. What is given back after midnight frees nothing new.
	w.clock.Add(14*time.Hour + 30*time.Minute - time.Millisecond)
	do("a moment before midnight", goodPIN, plxerr.RiskLimitExceeded)
	w.clock.Add(time.Millisecond)
	for range 3 {
		do("the new day", goodPIN, 0)
	}
	expect(t, "withdraw yesterday's", last.Withdraw(t.Context(), challenge), 0)
	do("over again", goodPIN, plxerr.RiskLimitExceeded)
}

// Verifies: USSD-025.
func TestParallelActionsShareTheDay_USSD_025(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	// The operator says nothing, so the smaller count applies.
	w.with(values{settings.UssdSimSwapUnknown: settings.TextValue("limits")})
	w.operator.swap = adapter.SIMSwap{}
	w.registry.limits[0].MaxAmountUnverifiedSIM, w.registry.limits[0].PerDayUnverifiedSIM = "10", 2
	var wg sync.WaitGroup
	errs := make([]error, 20)
	for n := range errs {
		i := w.begin("s")
		wg.Go(func() { _, errs[n] = i.Approve(t.Context(), pay("1"), goodPIN) })
	}
	wg.Wait()
	approved := 0
	for _, err := range errs {
		if err == nil {
			approved++
			continue
		}
		expect(t, "over the day", err, plxerr.RiskLimitExceeded)
	}
	if approved != 2 || w.auditor.count(session.EventActionApproved) != 2 || w.auditor.count(session.EventActionRefused) != 18 {
		t.Errorf("%d actions were approved, want 2, and each has to be recorded", approved)
	}
}

// Verifies: USSD-025.
func TestActionFailsClosed_USSD_025(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name    string
		disturb func(*world)
		want    plxerr.Code
		// sent says that the PIN was needed to find out.
		sent bool
	}{
		{"no cache", func(w *world) { w.cache.fail.Store("get", true) }, plxerr.TextSessionStateUnavailable, false},
		{"no registry", func(w *world) { w.registry.err = errors.New("away") }, 0, false},
		{"no challenge", func(w *world) { w.challenges.err = errors.New("away") }, 0, false},
		{"a limit that is no number", func(w *world) { w.registry.limits[0].MaxAmount = "many" }, 0, false},
		{"the app cannot be asked", func(w *world) {
			w.registry.limits[0].InAppApproval, w.deps.InApp = true, inApp{err: errors.New("away")}
		}, 0, false},
		{"no key of the institution", func(w *world) { w.registry.key = session.SealingKey{} }, plxerr.AuthDelegateFailed, false},
		{"an approval nobody recorded", func(w *world) { w.auditor.refuse = session.EventActionApproved }, 0, true},
		{"a refusal nobody recorded", func(w *world) {
			w.registry.limits, w.auditor.refuse = nil, session.EventActionRefused
		}, 0, false},
	} {
		w := newWorld(t, delegatetest.Options{})
		c.disturb(w)
		got, err := w.begin("s").Approve(t.Context(), pay("1"), goodPIN)
		if code, _ := plxerr.CodeOf(err); err == nil || code != c.want || got.ChallengeID != "" {
			t.Errorf("%s: got %v, want an error with the code %d", c.name, err, c.want)
		}
		if (w.verifications() > 0) != c.sent {
			t.Errorf("%s: the PIN was sent %d times", c.name, w.verifications())
		}
	}
	// What cannot be given back stays counted, and the person gets the first error.
	w := newWorld(t, delegatetest.Options{})
	w.registry.limits[0].PerDay = 1
	w.challenges.err, w.challenges.before = plxerr.New(plxerr.GatewayUpstreamFailed, "away"), func() { w.cache.fail.Store("swap", true) }
	_, err := w.begin("s").Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "no challenge and no cache", err, plxerr.GatewayUpstreamFailed)
	w.cache.fail.Clear()
	w.challenges.err, w.challenges.before = nil, nil
	_, err = w.begin("s").Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "after it", err, plxerr.RiskLimitExceeded)

	// An institution that approves nothing has not approved.
	w = newWorld(t, delegatetest.Options{})
	now := w.clock.Now().Unix()
	w.deps.Delegate = scripted{answer: delegate.Verified{Outcome: delegate.OK, UserID: userID, Lifetime: time.Minute, Token: token(map[string]any{
		"sid": "s", "cnf": map[string]any{"jkt": proofKey}, "iat": now, "exp": now + 60,
	})}}
	_, err = w.begin("s").Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "no approval", err, plxerr.USSDApprovalInvalid)
}

// Verifies: USSD-028.
// The app is asked once for an action, with what the person was shown and who
// they are, also when an exception and a limit both need its approval. A person
// who has to approve it there is told so, and one nobody knows is not.
func TestApprovalInTheApp_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{}).with(onlyByException)
	w.registry.exceptions = []session.Exception{{
		ID: "ex-1", Channel: "ussd", Factors: []session.Factor{session.FactorPIN, session.FactorInApp}, ExpiresAt: w.clock.Now().Add(time.Hour),
	}}
	w.registry.limits[0].InAppApproval = true
	app := &inAppOnce{}
	w.deps.InApp = app

	stranger := w.begin("s-0")
	_, err := stranger.Approve(t.Context(), pay("1"), goodPIN)
	if e := expect(t, "a person nobody knows", err, plxerr.ExceptionFactorsMissing); e[session.DetailApproval] != "" {
		t.Error("a person nobody knows is told to look into the app")
	}

	i := w.begin("s-1")
	i.Identify(t.Context())
	app.asked = nil
	_, err = i.Approve(t.Context(), pay("1"), goodPIN)
	if e := expect(t, "not approved yet", err, plxerr.ExceptionFactorsMissing); e[session.DetailApproval] != "app" || e[session.DetailMissing] != "inapp" {
		t.Errorf("the person is told %v", e)
	}
	if len(app.asked) != 1 || app.asked[0].UserID != userID || string(app.asked[0].Summary) != string(pay("1").Summary) ||
		app.asked[0].DataSource != "transfers" || app.asked[0].Operation != "pay" {
		t.Fatalf("the app was asked %d times, or for something else", len(app.asked))
	}
	if text := fmt.Sprintf("%v %+v", app.asked[0], app.asked[0]); strings.Contains(text, "Abeba") || strings.Contains(text, userID) {
		t.Error("a printed action says what it is")
	}

	app.approved, app.asked = true, nil
	_, err = i.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "approved", err, 0)
	if len(app.asked) != 1 {
		t.Errorf("the app was asked %d times for one action", len(app.asked))
	}
	_, err = i.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "the same again", err, plxerr.ExceptionFactorsMissing)
}
