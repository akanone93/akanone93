// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

const typedPIN = "SECRET-4711"

func invoke(name string, input pxl.Value) hostStep {
	return hostStep{name: "invokeFunction", key: "k-7", input: pxl.Map{"function": name, "input": input}}
}

// Verifies: CHN-025.
// A function runs with the version of the plugin's grant, wherever a device
// would run it, and only with a grant.
func TestInvokeFunction_CHN_025(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(nil)
	s := hostSession(t, r, h, "tasks", sessionOptions{})
	s.top().model.plugin.functions[0].version = 9
	res := invoke("shop.score", pxl.Map{"id": "7", "rate": decimal.New(150, 2)}).must(t, s)
	wantValue(t, "the output", res.output, pxl.Map{"score": int64(12), "seen": pxl.Map{"id": "7", "rate": "1.50"}})
	if i := h.invocations[0]; i.Plugin != "shop" || i.Version != 9 || i.IdempotencyKey != "k-7" {
		t.Errorf("invoked %+v", i)
	}
	fails := func(reply string, err error) func(Invocation) (json.RawMessage, error) {
		return func(Invocation) (json.RawMessage, error) { return json.RawMessage(reply), err }
	}
	business := (&plxerr.Error{Code: plxerr.FunctionBusinessError, Message: "SECRET"}).WithDetail("code", "too-old").WithDetail("messageKey", "shop.tooOld")
	for name, tc := range map[string]struct {
		invoke func(Invocation) (json.RawMessage, error)
		code   plxerr.Code
		kind   string
	}{
		"a business error": {fails("", business), plxerr.FunctionBusinessError, "function"},
		"a timeout":        {fails("", plxerr.New(plxerr.FunctionTimeout, "SECRET")), plxerr.FunctionTimeout, "timeout"},
		"a trap":           {fails("", plxerr.New(plxerr.FunctionTrapped, "SECRET")), plxerr.FunctionTrapped, "function"},
		"no code":          {fails("", errors.New("SECRET")), plxerr.FunctionTrapped, "function"},
		"not JSON":         {fails("SECRET", nil), plxerr.FunctionOutputInvalid, "function"},
		"too much":         {fails(`"`+strings.Repeat("x", 2<<20)+`"`, nil), plxerr.FunctionOutputTooLarge, "function"},
	} {
		h.invoke = tc.invoke
		_, err := invoke("shop.score", nil).run(t, s)
		t.Log(name)
		wantFailure(t, err, tc.code, tc.kind)
		if tc.code == plxerr.FunctionBusinessError {
			got := errorValue(err)
			wantValue(t, "the business code", got["code"], "too-old")
			wantValue(t, "the message key", got["messageKey"], "shop.tooOld")
		}
	}
	before := len(h.invocations)
	_, err := invoke("shop.other", nil).run(t, s)
	wantFailure(t, err, plxerr.FunctionCapabilityDenied, "permission")
	x := invoke("shop.score", nil)
	x.app = true
	_, err = x.run(t, s)
	wantFailure(t, err, plxerr.FunctionCapabilityDenied, "permission")
	_, err = invoke("shop.score", strings.Repeat("x", 2<<20)).run(t, s)
	wantFailure(t, err, plxerr.FunctionInputTooLarge, "validation")
	s.top().model.plugin.functions[0].attested = true
	_, err = invoke("shop.score", nil).run(t, s)
	wantFailure(t, err, plxerr.AssuranceInsufficient, "permission")
	s.top().model.plugin.functions[0].attested, s.top().model.plugin.functions[0].sca = false, true
	_, err = invoke("shop.score", nil).run(t, s)
	wantFailure(t, err, plxerr.ChannelElementRefused, "permission")
	if len(h.invocations) != before {
		t.Error("a refused invocation left the session")
	}
}

// Verifies: CHN-009.
// readConfig gives a live value the type the step names, and fails closed.
func TestReadConfig_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := configHost{fakeHost: hostWith(nil), values: map[string]ConfigValue{
		"name": {"string", json.RawMessage(`"Plux"`)}, "max": {"int", json.RawMessage(`5`)}, "rate": {"decimal", json.RawMessage(`"1.50"`)}, "on": {"bool", json.RawMessage(`true`)},
		"bad": {"int", json.RawMessage(`"SECRET"`)}, "worse": {"int", json.RawMessage(`SECRET`)}, "odd": {"int", json.RawMessage(`[]`)},
	}}
	s := hostSession(t, r, h, "tasks", sessionOptions{})
	read := func(key string, typ pxl.Value) hostStep {
		return hostStep{name: "readConfig", input: pxl.Map{"key": key, "type": typ}}
	}
	for _, tc := range []struct {
		key       string
		typ, want pxl.Value
	}{
		{"name", "string", "Plux"},
		{"max", int64(2), int64(5)},
		{"rate", "decimal", decimal.New(150, 2)},
		{"on", nil, true},
	} {
		wantValue(t, tc.key, read(tc.key, tc.typ).must(t, s).output, tc.want)
	}
	for key, typ := range map[string]pxl.Value{"name": "int", "bad": "int", "worse": nil, "odd": nil} {
		_, err := read(key, typ).run(t, s)
		wantFailure(t, err, plxerr.LiveConfigTypeMismatch, "validation")
	}
	_, err := read("name", "money").run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	h.err = errors.New("SECRET")
	s.host = h
	_, err = read("name", nil).run(t, s)
	wantFailure(t, err, plxerr.LiveConfigUnavailable, "network")
	s.host = h.fakeHost
	_, err = read("name", nil).run(t, s)
	wantFailure(t, err, plxerr.LiveConfigUnavailable, "network")
}

// institution accepts one PIN.
func institution(h *fakeHost) {
	h.verify = func(secret string) (Identity, error) {
		if secret != typedPIN {
			return Identity{}, (&plxerr.Error{Code: plxerr.PINRejected, Message: "SECRET " + secret}).WithDetail(detailAttempts, "2")
		}
		return Identity{Authenticated: true, User: map[string]json.RawMessage{"tier": json.RawMessage(`"gold"`)}}, nil
	}
	h.approve = func(_ Transaction, secret string) (Approval, error) {
		if secret != typedPIN {
			return Approval{}, plxerr.New(plxerr.PINRejected, "SECRET")
		}
		return Approval{ChallengeID: "ch-1", Signature: []byte("signed")}, nil
	}
}

// wantNoPIN looks for what was typed in everything that outlives the reply.
func wantNoPIN(t *testing.T, s *Session, more ...any) {
	t.Helper()
	if l, ok := s.loader.(*dataLoader); ok {
		if err := l.save(); err != nil {
			t.Fatal(err)
		}
	}
	for _, v := range append(more, string(snapshotOf(t, s)), s.problems, s.user, s.notices, s.host.(*fakeHost).calls, s.host.(*fakeHost).sms) {
		if strings.Contains(fmt.Sprintf("%v %+v %#v", v, v, v), "4711") {
			t.Errorf("the PIN is in a %T", v)
		}
	}
}

// Verifies: CHN-009, USSD-020.
// biometricAuth asks for the PIN, the institution checks it, and it is
// nowhere afterwards.
func TestBiometricAuth_USSD_020(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(nil)
	institution(h)
	s := hostSession(t, r, h, "tasks", sessionOptions{locale: "en"})
	x := hostStep{name: "biometricAuth", input: pxl.Map{"reason": "To see your balance"}, branches: []string{"success", "failure"}}
	q := x.must(t, s).ask
	if q.Kind != questionPIN || q.Lines[0] != "To see your balance" || q.Notice == "" || q.Error != "" {
		t.Fatalf("asked %+v", q)
	}
	again, err := x.answer(t, s, q, answer{secret: "SECRET-0000"})
	if err != nil || again.ask == nil || !strings.HasSuffix(again.ask.Error, "Attempts left: 2") || again.ask.Notice != q.Notice {
		t.Fatalf("a wrong PIN gives %+v (%v)", again.ask, err)
	}
	if s.authenticated {
		t.Error("a wrong PIN signs in")
	}
	wantNoPIN(t, s, again)
	res, err := x.answer(t, s, again.ask, answer{secret: typedPIN})
	if err != nil || res.output != true || res.branch != "success" {
		t.Fatalf("the PIN gives %+v (%v)", res, err)
	}
	wantValue(t, "user.tier", s.top().state.view().read([]string{"user", "tier"}), "gold")
	if !s.authenticated {
		t.Error("the person is not signed in")
	}
	wantNoPIN(t, s, res)
	if res, err := x.answer(t, s, q, answer{cancelled: true}); err != nil || res.output != false || res.branch != "failure" {
		t.Errorf("going back gives %+v (%v)", res, err)
	}
	x.branches = nil
	_, err = x.answer(t, s, q, answer{cancelled: true})
	wantFailure(t, err, plxerr.ActionCancelled, "cancelled")
	for code, kind := range map[plxerr.Code]string{plxerr.PINLockedOut: "custom", plxerr.SessionTokenInvalid: "custom"} {
		h.verify = func(string) (Identity, error) { return Identity{}, plxerr.New(code, "SECRET") }
		_, err = x.answer(t, s, q, answer{secret: typedPIN})
		wantFailure(t, err, code, kind)
	}
	h.verify = func(string) (Identity, error) { return Identity{}, context.DeadlineExceeded }
	_, err = x.answer(t, s, q, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.DataRequestTimeout, "timeout")
	h.verify = func(string) (Identity, error) { return Identity{}, nil }
	if res, err := x.answer(t, s, q, answer{secret: typedPIN}); err != nil || res.ask == nil {
		t.Errorf("an identity that is not verified gives %+v (%v)", res, err)
	}
	x.sensitive = []string{"reason"}
	_, err = x.run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	_, err = hostStep{name: "biometricAuth"}.run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
}

// Verifies: USSD-020, USSD-023.
// A button that signs in says how many attempts are left as a step that asks
// for the PIN does, in the person's language, and only when the institution
// refused the PIN: never of a lock, of no answer, or in words of the host.
func TestAttemptsOfASignInButton_USSD_020(t *testing.T) {
	t.Parallel()
	rel := testPage{root: column(txt("Protected"), w("BiometricButton", obj{"reason": "Why", "label": "Show"}, on("onSuccess", says("shown"))))}.release(t)
	left := func(code plxerr.Code, n string) error {
		return (&plxerr.Error{Code: code, Message: "SECRET"}).WithDetail(detailAttempts, n)
	}
	for _, c := range []struct {
		name, locale string
		err          error
		want         string
	}{
		{"wrong", "en", left(plxerr.PINRejected, "2"), "The PIN was not accepted. Attempts left: 2"},
		{"in Amharic", "am", left(plxerr.PINRejected, "1"), "የሚስጥር ቁጥሩ ተቀባይነት አላገኘም። የቀሩ ሙከራዎች፦ 1"},
		{"no number", "en", left(plxerr.PINRejected, "SECRET"), "The PIN was not accepted."},
		{"not counted", "en", plxerr.New(plxerr.PINRejected, "SECRET"), "The PIN was not accepted."},
		{"locked", "en", left(plxerr.PINLockedOut, "2"), "The PIN was not accepted."},
		{"no answer", "en", context.DeadlineExceeded, "The PIN was not accepted."},
		{"not signed in", "en", nil, "The PIN was not accepted."},
	} {
		p, h := play(t, rel, sessionOptions{locale: c.locale}), hostWith(nil)
		h.verify = func(string) (Identity, error) { return Identity{}, c.err }
		p.s.host = h
		p.choose("Show")
		now := p.reply(screen.Reply{Kind: screen.ReplySecret, Text: "0000"})
		if now.Error != c.want || now.Prompt == nil || now.Prompt.Kind != screen.PromptSecret {
			t.Errorf("%s: the screen says %q, want %q\n%s", c.name, now.Error, c.want, drawn(now))
		}
	}
}

func sign(amount string, payee string) hostStep {
	return hostStep{name: "signTransaction", branches: []string{"declined"}, input: pxl.Map{
		"transaction": "payments.pay", "payee": payee, "amount": pxl.Map{"amount": amount, "currency": "ETB"},
	}}
}

func pay(amount, payee string) hostStep {
	return hostStep{name: "apiCall", key: "pay-1", input: pxl.Map{"operation": "payments.pay", "input": pxl.Map{"amount": amount, "currency": "ETB", "payee": payee, "memo": "m"}}}
}

// Verifies: CHN-009, USSD-027.
// What is approved is what was shown, and only the call it was shown for
// carries the approval, once.
func TestSignTransaction_USSD_027(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	institution(h)
	s := hostSession(t, r, h, "tasks", sessionOptions{locale: "en", identity: signedIn()})
	const summary = `{"amount":"100.00","currency":"ETB","payee":"Abebe \"B\" & Co"}`
	x := sign("100.00", `Abebe "B" & Co`)
	x.input["amount"] = pxl.Money{Amount: decimal.New(10000, 2), Currency: "ETB"}
	q := x.must(t, s).ask
	if q.Kind != questionApproval || q.Notice == "" || strings.Join(q.Lines, "|") != `Amount: 100.00 ETB|To: Abebe "B" & Co` {
		t.Fatalf("asked %+v", q)
	}
	again, err := x.answer(t, s, q, answer{secret: "SECRET-0000"})
	if err != nil || again.ask == nil || again.ask.Error == "" {
		t.Fatalf("a wrong PIN gives %+v (%v)", again.ask, err)
	}
	res, err := x.answer(t, s, again.ask, answer{secret: typedPIN})
	if err != nil || res.output != "ch-1" || !res.sensitive {
		t.Fatalf("the PIN gives %+v (%v)", res, err)
	}
	if got := h.approved[1]; got.DataSource != "payments" || got.Operation != "pay" || string(got.Summary) != summary {
		t.Errorf("approved %s", got.Summary)
	}
	wantNoPIN(t, s, res, layer(s))
	// Another amount is not what was approved.
	if other := pay("999.00", `Abebe "B" & Co`).must(t, s); other.ask == nil || len(h.calls) != 0 {
		t.Fatal("an approval is good for another amount")
	}
	pay("100.00", `Abebe "B" & Co`).must(t, s)
	if c := h.calls[0]; c.Approval == nil || c.Approval.ChallengeID != "ch-1" || c.IdempotencyKey != "pay-1" {
		t.Errorf("the call carries %+v", c.Approval)
	}
	if again := pay("100.00", `Abebe "B" & Co`).must(t, s); again.ask == nil || len(h.calls) != 1 {
		t.Error("an approval is used twice")
	}
	if res, err := x.answer(t, s, q, answer{cancelled: true}); err != nil || res.branch != "declined" {
		t.Errorf("going back gives %+v (%v)", res, err)
	}
	x.branches = nil
	_, err = x.answer(t, s, q, answer{cancelled: true})
	wantFailure(t, err, plxerr.ActionCancelled, "cancelled")
}

func TestSignTransactionRefused(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	institution(h)
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	hidden := sign("1.00", "SECRET")
	hidden.sensitive = []string{"payee"}
	other := sign("1.00", "Abebe")
	other.input["transaction"] = "tasks.createTask"
	gone := sign("1.00", "Abebe")
	gone.input["transaction"] = "payments.gone"
	for name, tc := range map[string]struct {
		step hostStep
		code plxerr.Code
		kind string
	}{
		"a sensitive payee":        {hidden, plxerr.ActionValueInvalid, "validation"},
		"no payee":                 {sign("1.00", " "), plxerr.ActionValueInvalid, "validation"},
		"no amount":                {sign("", "Abebe"), plxerr.ActionValueInvalid, "validation"},
		"an unsigned operation":    {other, plxerr.TransactionRequiresGateway, "permission"},
		"an unknown one":           {gone, plxerr.DataSourceUnavailable, "custom"},
		"a payment without payee":  {hostStep{name: "apiCall", input: pxl.Map{"operation": "payments.pay", "input": pxl.Map{"amount": "1", "currency": "ETB"}}}, plxerr.SCADynamicLinkingMismatch, "permission"},
		"a payment without a body": {hostStep{name: "apiCall", input: pxl.Map{"operation": "payments.pay"}}, plxerr.SCADynamicLinkingMismatch, "permission"},
	} {
		res, err := tc.step.run(t, s)
		t.Log(name)
		wantFailure(t, err, tc.code, tc.kind)
		if res.ask != nil {
			t.Errorf("%s: asked before refusing", name)
		}
	}
	secret := pay("1.00", "SECRET")
	secret.sensitive = []string{"input"}
	_, err := secret.run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	// An answer to a question about something else approves nothing.
	x := sign("1.00", "Abebe")
	q := *x.must(t, s).ask
	q.Data = json.RawMessage(`{"source": "payments", "operation": "other", "summary": ""}`)
	_, err = x.answer(t, s, &q, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.USSDApprovalInvalid, "permission")
	if len(h.approved) != 0 || len(h.calls) != 0 {
		t.Error("something was approved or sent")
	}
	h.approve = func(Transaction, string) (Approval, error) { return Approval{}, nil }
	_, err = x.answer(t, s, x.must(t, s).ask, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.USSDApprovalInvalid, "permission")
	h.approve = func(Transaction, string) (Approval, error) {
		return Approval{}, plxerr.New(plxerr.RiskLimitExceeded, "SECRET")
	}
	_, err = x.answer(t, s, x.must(t, s).ask, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.RiskLimitExceeded, "permission")
}

// Verifies: USSD-027.
// An apiCall that needs an approval and has none asks for it itself.
func TestAPICallConfirmed_USSD_027(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	institution(h)
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	x := pay("5.00", "Abebe")
	q := x.must(t, s).ask
	if q == nil || q.Kind != questionApproval || len(h.calls) != 0 {
		t.Fatalf("a payment asks %+v", q)
	}
	if again, err := x.answer(t, s, q, answer{secret: "SECRET-0"}); err != nil || again.ask == nil {
		t.Errorf("a wrong PIN gives %+v (%v)", again, err)
	}
	_, err := x.answer(t, s, q, answer{cancelled: true})
	wantFailure(t, err, plxerr.ActionCancelled, "cancelled")
	_, err = pay("6.00", "Abebe").answer(t, s, q, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.SCADynamicLinkingMismatch, "permission")
	if len(h.calls) != 0 {
		t.Fatal("a payment that was not shown was sent")
	}
	res, err := x.answer(t, s, q, answer{secret: typedPIN})
	if err != nil || valueAt(res.output, []string{"ref"}) != "r-1" || h.calls[0].Approval == nil {
		t.Errorf("the PIN gives %+v (%v)", res, err)
	}
	wantNoPIN(t, s, res)
	create := hostStep{name: "apiCall", input: pxl.Map{"operation": "tasks.createTask"}}
	_, err = create.answer(t, s, q, answer{secret: typedPIN})
	wantFailure(t, err, plxerr.USSDApprovalInvalid, "permission")
}

// Verifies: USSD-020.
func TestLogoutHost_USSD_020(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	institution(h)
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	x := sign("1.00", "Abebe")
	if _, err := x.answer(t, s, x.must(t, s).ask, answer{secret: typedPIN}); err != nil {
		t.Fatal(err)
	}
	hostStep{name: "logout.host"}.must(t, s)
	if pay("1.00", "Abebe").must(t, s).ask == nil {
		t.Error("an approval outlives a logout")
	}
}

func sms(template string, more pxl.Map) hostStep {
	x := hostStep{name: "sendSms", key: "sms-1", input: pxl.Map{"template": template}}
	for k, v := range more {
		x.input[k] = v
	}
	return x
}

// Verifies: CHN-027.
// sendSms sends a template of the plugin in the session's language, to the
// person unless the plugin may write to others.
func TestSendSMS_CHN_027(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(nil)
	s := hostSession(t, r, h, "tasks", sessionOptions{})
	p := s.top().model.plugin
	params := pxl.Map{"params": pxl.Map{"ref": "r-1", "count": int64(2)}}
	sms("receipt", params).must(t, s)
	m := h.sms[0]
	if m.Plugin != "shop" || m.Template != "receipt" || m.Text != "Receipt r-1 x2" || m.To != "" || m.IdempotencyKey != "sms-1" || string(m.Params["ref"]) != `"r-1"` || string(m.Params["count"]) != "2" {
		t.Errorf("sent %+v", m)
	}
	to := pxl.Map{"to": "+251911000000", "params": params["params"]}
	_, err := sms("receipt", to).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	p.messaging = []string{"sms", "sms.anyRecipient"}
	sms("receipt", to).must(t, s)
	if h.sms[1].To != "+251911000000" {
		t.Errorf("sent to %q", h.sms[1].To)
	}
	for name, x := range map[string]hostStep{
		"an unknown template": sms("gone", params), "no template": {name: "sendSms"}, "a missing parameter": sms("receipt", nil),
		"another type": sms("receipt", pxl.Map{"params": pxl.Map{"ref": int64(1)}}), "no number": sms("receipt", pxl.Map{"to": "SECRET", "params": params["params"]}),
	} {
		_, err := x.run(t, s)
		t.Log(name)
		wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	}
	h.smsErr = plxerr.New(plxerr.SMSNotAllowed, "SECRET")
	_, err = sms("receipt", params).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	h.smsErr = nil
	before := len(h.sms)
	secret := sms("receipt", params)
	secret.sensitive = []string{"params"}
	_, err = secret.run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	p.messaging = nil
	_, err = sms("receipt", params).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	if len(h.sms) != before {
		t.Error("a refused message reached the host")
	}
}

// Verifies: CHN-009, CHN-027.
// What a device would open, share or copy goes to the person's own number.
func TestContentBySMS_CHN_027(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	r.app.channel = &appChannelModel{handoff: true, appLink: "https://link.example/app"}
	h := hostWith(nil)
	s := hostSession(t, r, h, "tasks", sessionOptions{locale: "am"})
	p := s.top().model.plugin
	p.messaging = nil
	step := func(name string, input pxl.Map) hostStep { return hostStep{name: name, input: input} }
	for want, x := range map[string]hostStep{
		"https://api.example.com/x?a=1": step("openUrl", pxl.Map{"url": "https://api.example.com/x?a=1"}),
		"https://a.example.org/":        step("openUrl", pxl.Map{"url": "https://a.example.org/"}),
		"https://link.example/app/deep": step("openUrl", pxl.Map{"url": "https://link.example/app/deep"}),
		"Look\nhttps://x.example":       step("share", pxl.Map{"text": "Look", "url": "https://x.example"}),
		"copied":                        step("copyToClipboard", pxl.Map{"text": "copied"}),
		"https://link.example/app":      step("sendAppLink", nil),
	} {
		h.sms, s.notices = nil, nil
		x.must(t, s)
		if len(h.sms) != 1 || h.sms[0].Text != want || h.sms[0].Template != "" || h.sms[0].To != "" || h.sms[0].Plugin != "shop" {
			t.Errorf("%s sent %+v", x.name, h.sms)
		}
		if x.name == "sendAppLink" { // Its page says so itself.
			continue
		}
		if len(s.notices) != 1 || s.notices[0].Text != "ኤስኤምኤስ ተልኮልዎታል።" {
			t.Errorf("%s says %v", x.name, s.notices)
		}
	}
	secure := *s.top().model
	secure.secure = true
	h.sms = nil
	secret := step("share", pxl.Map{"text": "SECRET"})
	secret.sensitive = []string{"text"}
	for name, tc := range map[string]struct {
		step hostStep
		code plxerr.Code
		kind string
	}{
		"another domain":     {step("openUrl", pxl.Map{"url": "https://SECRET.example"}), plxerr.OpenURLBlocked, "permission"},
		"the bare domain":    {step("openUrl", pxl.Map{"url": "https://example.org"}), plxerr.OpenURLBlocked, "permission"},
		"not https":          {step("openUrl", pxl.Map{"url": "http://api.example.com"}), plxerr.OpenURLBlocked, "permission"},
		"with a user":        {step("openUrl", pxl.Map{"url": "https://SECRET@api.example.com"}), plxerr.OpenURLBlocked, "permission"},
		"no address":         {step("openUrl", nil), plxerr.ActionValueInvalid, "validation"},
		"nothing to share":   {step("share", pxl.Map{"text": ""}), plxerr.ActionValueInvalid, "validation"},
		"a file":             {step("share", pxl.Map{"file": pxl.Map{}}), plxerr.ChannelElementRefused, "custom"},
		"another type":       {step("share", pxl.Map{"text": int64(1)}), plxerr.ActionValueInvalid, "validation"},
		"a long text":        {step("copyToClipboard", pxl.Map{"text": strings.Repeat("x", 10_001)}), plxerr.ClipboardBlocked, "validation"},
		"an empty text":      {step("copyToClipboard", pxl.Map{"text": ""}), plxerr.ActionValueInvalid, "validation"},
		"no text":            {step("copyToClipboard", nil), plxerr.ActionValueInvalid, "validation"},
		"a sensitive value":  {secret, plxerr.SMSNotAllowed, "permission"},
		"a graph of the app": {hostStep{name: "openUrl", app: true, input: pxl.Map{"url": "https://api.example.com"}}, plxerr.OpenURLBlocked, "permission"},
	} {
		_, err := tc.step.run(t, s)
		t.Log(name)
		wantFailure(t, err, tc.code, tc.kind)
	}
	s.top().model = &secure
	_, err := step("copyToClipboard", pxl.Map{"text": "x"}).run(t, s)
	wantFailure(t, err, plxerr.ClipboardBlocked, "permission")
	r.app.channel = &appChannelModel{}
	_, err = step("share", pxl.Map{"text": "x"}).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	_, err = step("sendAppLink", nil).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "permission")
	if len(h.sms) != 0 {
		t.Errorf("a refused step sent %+v", h.sms)
	}
	p.messaging, h.smsErr = []string{"sms"}, errors.New("SECRET")
	_, err = step("share", pxl.Map{"text": "x"}).run(t, s)
	wantFailure(t, err, plxerr.SMSNotAllowed, "custom")
}

func TestPointerValue(t *testing.T) {
	t.Parallel()
	doc, _ := readJSON([]byte(`{"a/b": {"~": [1, {"c": "x"}]}}`))
	for pointer, want := range map[string]any{"/a~1b/~0/1/c": "x", "/a~1b/~0/01/c": nil, "/a~1b/~0/9": nil, "a": nil, "/gone/x": nil, "/a~1b/~0/1/c/d": nil} {
		if got := pointerValue(doc, pointer); got != want {
			t.Errorf("%s leads to %v, want %v", pointer, got, want)
		}
	}
	if pointerValue("x", "") != "x" {
		t.Error("the empty pointer is not the document")
	}
}
