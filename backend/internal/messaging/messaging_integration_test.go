// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// Verifies: CHN-027.
// A device names a template; the person's own number gets it in the language
// the device shows, once for a key, and neither the number nor the text is
// kept anywhere in clear.
func TestSendFromDevice_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	request := w.fromDevice("pay-1")
	request.Locale = "am-ET"
	id, err := w.svc.SendFromDevice(w.ctx, request)
	if err != nil {
		t.Fatal(err)
	}
	if got := w.row(id); got.State != messaging.StateQueued || !got.Body {
		t.Fatalf("a queued message is %+v", got)
	}
	wantClean(t, "the outbox or the audit log", w.stored())
	again, err := w.svc.SendFromDevice(w.ctx, w.fromDevice("pay-1"))
	if err != nil || again != id {
		t.Errorf("a repeated key gave another message, %v", err)
	}
	w.pass()
	sent := w.operator.Messages()
	if len(sent) != 1 {
		t.Fatalf("%d messages were sent, want 1", len(sent))
	}
	if m := sent[0]; m.ID != id || m.MSISDN != ownNumber || m.Sender != "Demo" || m.Text != "ተከፍሏል "+amount || m.Encoding != adapter.EncodingUCS2 {
		t.Error("the operator got another message than the template")
	}
	got := w.row(id)
	if got.State != messaging.StateSent || got.Body || got.ProviderID == "" {
		t.Fatalf("a sent message is %+v", got)
	}
	if err := w.operator.Report(w.ctx, got.ProviderID, adapter.DeliveryDelivered); err != nil {
		t.Fatal(err)
	}
	if list := w.list(); len(list) != 1 || list[0].ID != id || list[0].State != messaging.StateDelivered || list[0].Plugin != "notes" ||
		list[0].Template != "receipt" || list[0].Channel != messaging.ChannelApp || list[0].Segments != 1 {
		t.Errorf("the list shows %+v", list)
	}
	wantClean(t, "the outbox or the audit log", w.stored())
	entries := w.audited()
	if len(entries) != 1 || entries[0].TargetID != id || !strings.Contains(entries[0].Detail, "template notes/receipt to the person, channel app, 1 segments") {
		t.Errorf("the audit log has %+v", entries)
	}
	// Another recipient is allowed here, by the plugin, the app and the
	// environment.
	request = w.fromDevice("pay-2")
	request.To = otherNumber
	if _, err := w.svc.SendFromDevice(w.ctx, request); err != nil {
		t.Fatal(err)
	}
	w.pass()
	if sent = w.operator.Messages(); len(sent) != 2 || sent[1].MSISDN != otherNumber || sent[1].Encoding != adapter.EncodingGSM7 {
		t.Error("the other recipient did not get the message")
	}
	if entries = w.audited(); !strings.Contains(entries[1].Detail, "to another recipient") {
		t.Errorf("the audit log has %+v", entries[1])
	}
	wantClean(t, "the outbox or the audit log", w.stored())
}

// Verifies: CHN-027, USSD-030.
// A text session sends templates and what the app hands over to the number of
// the session.
func TestSendFromSession_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	host := w.session(schema.MessagingCapabilitySms)
	for i, m := range []textrt.TemplateSMS{
		{Plugin: "notes", Template: "receipt", Text: "Paid " + amount, IdempotencyKey: "step-1"},
		{Plugin: "notes", Template: "receipt", Text: "Paid " + amount, IdempotencyKey: "step-1"},
		{Plugin: "notes", Template: "receipt", To: ownNumber, Text: "Paid " + amount, IdempotencyKey: "step-2"},
		{Text: "https://shop.example/a", IdempotencyKey: "step-3"},
	} {
		if err := host.SendSMS(w.ctx, m); err != nil {
			t.Fatalf("message %d: %v", i, err)
		}
	}
	w.pass()
	sent := w.operator.Messages()
	if len(sent) != 3 || slices.ContainsFunc(sent, func(m adapter.SMS) bool { return m.MSISDN != ownNumber }) {
		t.Fatalf("%d messages were sent, want 3 to the person", len(sent))
	}
	wantCode(t, "another recipient without the capability",
		host.SendSMS(w.ctx, textrt.TemplateSMS{Plugin: "notes", Template: "receipt", To: otherNumber, Text: "x", IdempotencyKey: "a"}), plxerr.SMSNotAllowed)
	wantCode(t, "a link to another recipient",
		w.session(schema.MessagingCapabilitySms, schema.MessagingCapabilitySmsAnyRecipient).
			SendSMS(w.ctx, textrt.TemplateSMS{To: otherNumber, Text: "x", IdempotencyKey: "b"}), plxerr.SMSNotAllowed)
	wantCode(t, "a plugin without the capability",
		w.session().SendSMS(w.ctx, textrt.TemplateSMS{Plugin: "notes", Template: "receipt", Text: "x", IdempotencyKey: "c"}), plxerr.SMSNotAllowed)
	wantClean(t, "the outbox or the audit log", w.stored())
	if entries := w.audited(); len(entries) != 3 || !strings.Contains(entries[2].Detail, "a link or text of the app to the person, channel ussd") {
		t.Errorf("the audit log has %+v", entries)
	}
}

// Verifies: CHN-027.
// Every refusal has its code and shows neither a number nor a text, and
// nothing is queued for it.
func TestRefusals_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	// Phones may send there too, so that only the missing release refuses.
	if _, err := w.svc.UpdateSettings(w.ctx, w.Owner, messaging.Settings{App: w.App, Environment: w.Envs["development"], FromDevices: true}); err != nil {
		t.Fatal(err)
	}
	other := func(m *messaging.DeviceMessage) { m.To = otherNumber }
	for _, c := range []struct {
		name   string
		world  func()
		change func(*messaging.DeviceMessage)
		want   plxerr.Code
	}{
		{name: "no user token", change: func(m *messaging.DeviceMessage) { m.UserToken = "" }, want: plxerr.UserTokenInvalid},
		{name: "a wrong user token", change: func(m *messaging.DeviceMessage) { m.UserToken = "other" }, want: plxerr.UserTokenInvalid},
		{name: "no number", world: func() { w.claims = map[string]any{"phone_number_verified": true} }, want: plxerr.SMSNotAllowed},
		{name: "an unverified number", world: func() { w.claims["phone_number_verified"] = false }, want: plxerr.SMSNotAllowed},
		{name: "a number that says nothing of it", world: func() { delete(w.claims, "phone_number_verified") }, want: plxerr.SMSNotAllowed},
		{name: "a word in place of true", world: func() { w.claims["phone_number_verified"] = "true" }, want: plxerr.SMSNotAllowed},
		{name: "a claim that is no number", world: func() { w.claims["phone_number"] = "0911" }, want: plxerr.SMSNotAllowed},
		{name: "another recipient of an unverified person", world: func() { w.claims["phone_number_verified"] = false }, change: other, want: plxerr.SMSNotAllowed},
		{name: "another recipient where the environment forbids it", world: func() { w.setting = "off" }, change: other, want: plxerr.SMSNotAllowed},
		{name: "a recipient that is no number", change: func(m *messaging.DeviceMessage) { m.To = "0922334455" }, want: plxerr.InvalidFormat},
		{name: "a sensitive value", change: func(m *messaging.DeviceMessage) { m.Template, m.Params = "code", []byte(`{"code": "`+amount+`"}`) }, want: plxerr.SMSNotAllowed},
		{name: "a template nobody declared", change: func(m *messaging.DeviceMessage) { m.Template = "other" }, want: plxerr.SMSTemplateInvalid},
		{name: "a parameter nobody declared", change: func(m *messaging.DeviceMessage) {
			m.Params = []byte(`{"amount": "1", "text": "` + amount + `"}`)
		}, want: plxerr.SMSTemplateInvalid},
		{name: "a version nobody released", change: func(m *messaging.DeviceMessage) { m.Version = 4 }, want: plxerr.ResourceNotFound},
		{name: "the app in place of a plugin", change: func(m *messaging.DeviceMessage) { m.Plugin, m.Version = "", 1 }, want: plxerr.ResourceNotFound},
		{name: "another environment", change: func(m *messaging.DeviceMessage) { m.Device.Environment = w.Envs["development"] }, want: plxerr.ResourceNotFound},
		{name: "no idempotency key", change: func(m *messaging.DeviceMessage) { m.IdempotencyKey = "" }, want: plxerr.InvalidFormat},
	} {
		w.claims, w.setting = map[string]any{"phone_number": ownNumber, "phone_number_verified": true}, "approval"
		if c.world != nil {
			c.world()
		}
		m := w.fromDevice("k")
		if c.change != nil {
			c.change(&m)
		}
		_, err := w.svc.SendFromDevice(w.ctx, m)
		wantCode(t, c.name, err, c.want)
	}
	if list := w.list(); len(list) != 0 {
		t.Errorf("%d refused messages were queued", len(list))
	}
}

// Verifies: CHN-027.
// What the app does not approve its plugin may not do, although the plugin
// declares it.
func TestApproval_CHN_027(t *testing.T) {
	t.Parallel()
	w := worldOf(t, `["sms"]`)
	w.send("own")
	m := w.fromDevice("other")
	m.To = otherNumber
	_, err := w.svc.SendFromDevice(w.ctx, m)
	wantCode(t, "another recipient without the app's approval", err, plxerr.SMSNotAllowed)
}

// Verifies: CHN-027.
// The limits per number and day, per app and minute, and of segments hold,
// also for messages that come at once.
func TestLimits_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	tighten := func(k limits.Key, v int64) {
		t.Helper()
		set, err := limits.Defaults().Tighten(k, limits.ScopeOrganization, v)
		if err != nil {
			t.Fatal(err)
		}
		w.limits = set
	}
	tighten(limits.SmsPerNumberPerDay, 3)
	var wg sync.WaitGroup
	errs := make([]error, 8)
	for i := range errs {
		wg.Go(func() { _, errs[i] = w.svc.SendFromDevice(w.ctx, w.fromDevice(fmt.Sprint("day-", i))) })
	}
	wg.Wait()
	accepted := 0
	for _, err := range errs {
		if err == nil {
			accepted++
			continue
		}
		wantCode(t, "a message above the daily limit", err, plxerr.LimitExceeded)
	}
	if accepted != 3 {
		t.Errorf("%d messages of 8 at once were accepted, want 3", accepted)
	}
	w.later(24*time.Hour + time.Minute)
	w.send("next day")

	w.later(25 * time.Hour)
	tighten(limits.SmsPerAppPerMinute, 1)
	w.send("minute 1")
	_, err := w.svc.SendFromDevice(w.ctx, w.fromDevice("minute 2"))
	wantCode(t, "a second message in the minute", err, plxerr.RateLimited)
	w.send("minute 1")
	w.later(time.Minute)
	w.send("minute 2")

	w.later(25 * time.Hour)
	tighten(limits.SmsSegmentsPerMessage, 1)
	err = w.session(schema.MessagingCapabilitySms).SendSMS(w.ctx, textrt.TemplateSMS{Plugin: "notes", Template: "receipt", Text: strings.Repeat("a", 161), IdempotencyKey: "long"})
	wantCode(t, "a message of two segments", err, plxerr.LimitExceeded)
}

// Verifies: USSD-030.
// The body is gone with the statement that ends the wait, whichever way it
// ends, and the database refuses one that would keep it.
func TestBody_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	sent := w.send("sent")
	w.pass()
	w.operator.fail = func(int) error { return plxerr.New(plxerr.InvalidFormat, "the text for %s", ownNumber) } //nolint:wrapcheck // a test
	failed := w.send("failed")
	w.pass()
	w.operator.fail = func(int) error { return messaging.ErrNotSent }
	expired := w.send("expired")
	w.pass()
	if got := w.row(expired); got.State != messaging.StateQueued || !got.Body {
		t.Errorf("a message that waits is %+v", got)
	}
	_, err := w.exec(`UPDATE sms_messages SET state = 'sent' WHERE id = $1`, expired)
	var pg *pgconn.PgError
	if !errors.As(err, &pg) || pg.Code != "23514" {
		t.Errorf("the database kept a body after the hand-over: %v", err)
	}
	w.later(24 * time.Hour)
	w.pass()
	for id, want := range map[string]row{
		sent:    {State: messaging.StateSent, ProviderID: "sim-sms-1", Attempts: 1},
		failed:  {State: messaging.StateFailed, Reason: plxerr.InvalidFormat.String(), Attempts: 1},
		expired: {State: messaging.StateExpired, Reason: "not-sent", Attempts: 1},
	} {
		if got := w.row(id); got != want {
			t.Errorf("the message is %+v, want %+v", got, want)
		}
	}
	wantClean(t, "the outbox or the audit log", w.stored())

	// Where no sender runs, the maintenance sweep ends the wait.
	alone := w.send("alone")
	w.later(24 * time.Hour)
	if _, err := w.svc.Sweep(w.ctx, w.Org); err != nil {
		t.Fatal(err)
	}
	if got := w.row(alone); got.State != messaging.StateExpired || got.Body {
		t.Errorf("after the sweep the message is %+v", got)
	}
}

// Verifies: USSD-030.
// A message is tried again only when the operator certainly does not have it,
// and at most five times.
func TestRetries_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.operator.fail = func(int) error { return fmt.Errorf("no connection: %w", messaging.ErrNotSent) }
	id := w.send("down")
	for attempt := 1; attempt <= 5; attempt++ {
		w.pass()
		if got := w.row(id).Attempts; got != attempt {
			t.Fatalf("after pass %d the message had %d attempts", attempt, got)
		}
		w.pass()
		if got := w.row(id).Attempts; got != attempt {
			t.Fatalf("the message did not wait after attempt %d", attempt)
		}
		w.later(time.Hour)
	}
	if got := w.row(id); got.State != messaging.StateFailed || got.Reason != "not-sent" || got.Body {
		t.Errorf("after five attempts the message is %+v", got)
	}

	w.operator.fail = func(int) error { return errors.New("the answer did not come for " + ownNumber) }
	unclear := w.send("unclear")
	before := w.operator.calls
	w.pass()
	w.later(time.Hour)
	w.pass()
	if got := w.row(unclear); w.operator.calls != before+1 || got.State != messaging.StateFailed || got.Reason != "unclear" || got.Body {
		t.Errorf("after an unclear answer the message is %+v", got)
	}

	// An operator that knows a repeated ID may be asked again.
	w.operator.dedup = true
	first := w.operator.calls + 1
	w.operator.fail = func(n int) error {
		if n == first {
			return errors.New("the answer did not come")
		}
		return nil
	}
	known := w.send("known")
	w.pass()
	w.later(time.Hour)
	w.pass()
	if got := w.row(known); got.State != messaging.StateSent || got.Attempts != 2 {
		t.Errorf("after a repeat the message is %+v", got)
	}
}

// Verifies: USSD-030.
// A sender that dies leaves a message nobody can say was handed over. It is
// not sent a second time.
func TestAbandoned_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	id := w.send("abandoned")
	if n, err := w.exec(`UPDATE sms_messages SET state = 'sending', attempts = 1, next_attempt_at = $2 WHERE id = $1`, id, w.Now.Add(time.Minute)); err != nil || n != 1 {
		t.Fatal(n, err)
	}
	w.pass()
	if got := w.row(id); got.State != messaging.StateSending {
		t.Errorf("another sender took a message whose lease runs: %+v", got)
	}
	w.later(2 * time.Minute)
	w.pass()
	if got := w.row(id); got.State != messaging.StateFailed || got.Reason != "unclear" || got.Body {
		t.Errorf("the abandoned message is %+v", got)
	}
	if n := len(w.operator.Messages()); n != 0 {
		t.Errorf("%d messages were sent", n)
	}
}

// Verifies: USSD-030. Two senders share the outbox and send each message
// once.
func TestRace_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	want := map[string]bool{}
	for i := range 10 {
		want[w.send(fmt.Sprint("race-", i))] = true
	}
	senders := []*messaging.Sender{w.sender, w.newSender(w.DB), w.newSender(w.DB)}
	var wg sync.WaitGroup
	errs := make([]error, len(senders))
	for i, s := range senders {
		wg.Go(func() {
			for range 3 {
				_, err := s.Pass(w.ctx)
				errs[i] = errors.Join(errs[i], err)
			}
		})
	}
	wg.Wait()
	if err := errors.Join(errs...); err != nil {
		t.Fatal(err)
	}
	sent := w.operator.Messages()
	for _, m := range sent {
		delete(want, m.ID)
	}
	if len(sent) != 10 || len(want) != 0 {
		t.Errorf("%d hand-overs of 10 messages, %d messages left out", len(sent), len(want))
	}
}

// Verifies: USSD-030.
// Reports may repeat and come in any order: a final state stays, and a reason
// that is no code is dropped.
func TestReports_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	report := func(state adapter.DeliveryState, reason string) adapter.DeliveryReport {
		return adapter.DeliveryReport{Adapter: w.adapter, State: state, Reason: reason, At: w.Now}
	}
	pending, delivered := report(adapter.DeliveryPending, ""), report(adapter.DeliveryDelivered, "")
	for _, c := range []struct {
		name    string
		reports []adapter.DeliveryReport
		state   string
		reason  string
	}{
		{"in order", []adapter.DeliveryReport{pending, delivered}, messaging.StateDelivered, ""},
		{"repeated and out of order", []adapter.DeliveryReport{delivered, pending, delivered, report(adapter.DeliveryFailed, "24")}, messaging.StateDelivered, ""},
		{"failed", []adapter.DeliveryReport{report(adapter.DeliveryFailed, "UNDELIV:24"), delivered}, messaging.StateFailed, "UNDELIV:24"},
		{"a reason with a text", []adapter.DeliveryReport{report(adapter.DeliveryFailed, "no route to "+ownNumber)}, messaging.StateFailed, ""},
		{"a reason with a number", []adapter.DeliveryReport{report(adapter.DeliveryFailed, ownNumber[1:])}, messaging.StateFailed, ""},
	} {
		id := w.send(c.name)
		w.pass()
		provider := w.row(id).ProviderID
		for _, r := range c.reports {
			r.ProviderID = provider
			if err := w.sender.Report(w.ctx, w.adapter, r); err != nil {
				t.Errorf("%s: %v", c.name, err)
			}
		}
		if got := w.row(id); got.State != c.state || got.Reason != c.reason {
			t.Errorf("%s: the message is %+v", c.name, got)
		}
	}
	unknown := delivered
	unknown.ProviderID = "sim-sms-999"
	wantCode(t, "a report nobody knows", w.sender.Report(w.ctx, w.adapter, unknown), plxerr.ResourceNotFound)
	unknown.ProviderID = "sim-sms-1"
	wantCode(t, "a report of another connection", w.sender.Report(w.ctx, w.NewID(t), unknown), plxerr.ResourceNotFound)
}

// Verifies: CHN-027.
// The settings say what sends and which templates are off. A change needs the
// permission and the current version.
func TestSettings_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	production := w.Envs["production"]
	now, err := w.svc.GetSettings(w.ctx, w.Viewer, w.App, production)
	if err != nil || now.Version != 1 || now.Adapter != w.adapter || now.Sender != "Demo" {
		t.Fatalf("the settings are %+v, %v", now, err)
	}
	change := now
	change.DisabledTemplates = []string{"notes/receipt", "notes/code", "notes/receipt"}
	_, err = w.svc.UpdateSettings(w.ctx, w.Viewer, change)
	wantCode(t, "a change by a viewer", err, plxerr.PermissionDenied)
	now, err = w.svc.UpdateSettings(w.ctx, w.Owner, change)
	if err != nil || now.Version != 2 || !slices.Equal(now.DisabledTemplates, []string{"notes/code", "notes/receipt"}) {
		t.Fatalf("the settings are %+v, %v", now, err)
	}
	_, err = w.svc.UpdateSettings(w.ctx, w.Owner, change)
	wantCode(t, "a change of an old version", err, plxerr.RevisionConflict)
	_, err = w.svc.SendFromDevice(w.ctx, w.fromDevice("off"))
	wantCode(t, "a template that is off", err, plxerr.SMSNotAllowed)

	list, err := w.svc.ListTemplates(w.ctx, w.Viewer, w.App, production)
	if err != nil || len(list) != 3 {
		t.Fatalf("%d templates, %v", len(list), err)
	}
	if got := list[2]; got.Plugin != "notes" || got.Key != "receipt" || got.Enabled || got.Description != "After a payment" ||
		got.Texts["en"] != "Paid {amount}" || got.Texts["am"] != "ተከፍሏል {amount}" || !slices.Equal(got.Params, []string{"amount"}) {
		t.Errorf("the template is %+v", got)
	}
	if got := list[1]; got.Key != "hello" || !got.Enabled || got.Texts["en"] != "Welcome" {
		t.Errorf("the template is %+v", got)
	}
	if list, err = w.svc.ListTemplates(w.ctx, w.Viewer, w.App, w.Envs["development"]); err != nil || len(list) != 0 {
		t.Errorf("an environment without a release has %d templates, %v", len(list), err)
	}

	for _, c := range []struct {
		name   string
		change func(*messaging.Settings)
		want   plxerr.Code
	}{
		{"a connection nobody has", func(s *messaging.Settings) { s.Adapter = w.NewID(t) }, plxerr.ResourceNotFound},
		{"a sender that is a sentence", func(s *messaging.Settings) { s.Sender = "Call us today" }, plxerr.InvalidFormat},
		{"a template without its plugin", func(s *messaging.Settings) { s.DisabledTemplates = []string{"receipt"} }, plxerr.InvalidFormat},
		{"an environment of nobody", func(s *messaging.Settings) { s.Environment = w.NewID(t) }, plxerr.ResourceNotFound},
	} {
		s := now
		c.change(&s)
		_, err := w.svc.UpdateSettings(w.ctx, w.Owner, s)
		wantCode(t, c.name, err, c.want)
	}
	if _, err := w.exec(`UPDATE ussd_adapters SET profile = 'http-generic' WHERE id = $1`, w.adapter); err != nil {
		t.Fatal(err)
	}
	_, err = w.svc.UpdateSettings(w.ctx, w.Owner, now)
	wantCode(t, "a connection without SMS", err, plxerr.AdapterCapabilityMissing)

	now.Adapter = ""
	if _, err = w.svc.UpdateSettings(w.ctx, w.Owner, now); err != nil {
		t.Fatal(err)
	}
	_, err = w.svc.SendFromDevice(w.ctx, w.fromDevice("none"))
	wantCode(t, "a message without a connection", err, plxerr.PreconditionFailed)
}

// Verifies: USSD-030.
// The record of a message is deleted after userData.retentionDays; one that
// still waits stays.
func TestSweep_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	set, err := limits.Defaults().Tighten(limits.UserDataRetentionDays, limits.ScopeOrganization, 30)
	if err != nil {
		t.Fatal(err)
	}
	w.limits = set
	w.send("old")
	w.pass()
	w.later(29 * 24 * time.Hour)
	young := w.send("young")
	if n, err := w.svc.Sweep(w.ctx, w.Org); err != nil || n != 0 {
		t.Errorf("the sweep deleted %d records before their time, %v", n, err)
	}
	w.later(2 * 24 * time.Hour)
	if n, err := w.svc.Sweep(w.ctx, w.Org); err != nil || n != 1 {
		t.Errorf("the sweep deleted %d records, %v, want 1", n, err)
	}
	if list := w.list(); len(list) != 1 || list[0].ID != young {
		t.Errorf("%d records are left", len(list))
	}
}

// Verifies: USSD-030, CHN-027.
// The database role of the ussd role has the rights to queue what a session
// sends, to send it and to record its reports.
func TestDatabaseRole_USSD_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	db := asRole(t, w)
	svc, err := messaging.New(messaging.Options{
		DB: db, Audit: w.Log, IDs: w.Gen, Counter: noCount{}, Keys: w.keys, Now: w.Clock,
		Limits: func(context.Context, pgx.Tx, messaging.Scope) (limits.Set, error) { return limits.Defaults(), nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	w.svc = svc
	host := w.session(schema.MessagingCapabilitySms)
	if err := host.SendSMS(w.ctx, textrt.TemplateSMS{
		Plugin: "notes", Template: "receipt", Params: map[string]json.RawMessage{}, Text: "Paid " + amount, IdempotencyKey: "role",
	}); err != nil {
		t.Fatal(err)
	}
	w.sender = w.newSender(db)
	w.pass()
	sent := w.operator.Messages()
	if len(sent) != 1 {
		t.Fatalf("%d messages were sent, want 1", len(sent))
	}
	got := w.row(sent[0].ID)
	if err := w.sender.Report(w.ctx, w.adapter, adapter.DeliveryReport{ProviderID: got.ProviderID, State: adapter.DeliveryDelivered}); err != nil {
		t.Fatal(err)
	}
	if got = w.row(sent[0].ID); got.State != messaging.StateDelivered || got.Body {
		t.Errorf("the message is %+v", got)
	}
}

// noCount counts nothing.
type noCount struct{}

func (noCount) Increment(context.Context, string, time.Duration) (int64, error) { return 1, nil }

// asRole connects to the world's database as plux_ussd (DEP-063). The test
// skips where an administrator has not created the role.
func asRole(t *testing.T, w *world) *storage.DB {
	t.Helper()
	_, _ = w.DB.Pool().Exec(w.ctx, `GRANT plux_ussd TO CURRENT_USER`)
	var member bool
	if err := w.DB.Pool().QueryRow(w.ctx, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = 'plux_ussd'), false)`).Scan(&member); err != nil {
		t.Fatal(err)
	}
	if !member {
		t.Skip("the test user cannot act as plux_ussd; see internal/ussd")
	}
	var schemaName string
	if err := w.DB.Pool().QueryRow(w.ctx, `SELECT current_schema()`).Scan(&schemaName); err != nil {
		t.Fatal(err)
	}
	u, err := url.Parse(storagetest.URL())
	if err != nil {
		t.Fatal("the test database URL is not a URL")
	}
	q := u.Query()
	q.Set("search_path", schemaName)
	q.Set("role", "plux_ussd")
	u.RawQuery = q.Encode()
	db, err := storage.Open(w.ctx, storage.Options{URL: u.String(), MaxConnections: 2})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(db.Close)
	return db
}

// Verifies: CHN-027.
// No phone sends before somebody switched it on for its environment, and none
// does once it is switched off again, whatever token it still holds.
func TestSendFromDevice_IsOffByDefault_CHN_027(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	production := w.Envs["production"]
	scope := messaging.Scope{Organization: w.Org, App: w.App, Environment: production}
	if err := w.svc.FromDevices(w.ctx, scope); err != nil {
		t.Errorf("switched on: %v", err)
	}
	other := scope
	other.Environment = w.Envs["development"]
	wantCode(t, "an environment nobody has set anything for", w.svc.FromDevices(w.ctx, other), plxerr.SMSNotAllowed)
	fresh, err := w.svc.UpdateSettings(w.ctx, w.Owner, messaging.Settings{App: w.App, Environment: other.Environment, Adapter: w.adapter})
	if err != nil || fresh.FromDevices {
		t.Fatalf("new settings let phones send: %v", err)
	}
	wantCode(t, "new settings", w.svc.FromDevices(w.ctx, other), plxerr.SMSNotAllowed)

	now, err := w.svc.GetSettings(w.ctx, w.Viewer, w.App, production)
	if err != nil || !now.FromDevices {
		t.Fatalf("the settings are %+v, %v", now, err)
	}
	now.FromDevices = false
	if _, err := w.svc.UpdateSettings(w.ctx, w.Owner, now); err != nil {
		t.Fatal(err)
	}
	_, err = w.svc.SendFromDevice(w.ctx, w.fromDevice("later"))
	wantCode(t, "a phone after it was switched off", err, plxerr.SMSNotAllowed)
}
