// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"fmt"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Verifies: CHN-012, USSD-017, SCH-012, ACT-031.
//
// An amount, a phone number and an IBAN are personal and no secrets: the
// sealed state keeps them, so that a form can ask for more after them. No
// trace and no event has them, nor what a step made of them. A PIN is in
// neither.
func TestTypedValuesOutliveAKey_CHN_012(t *testing.T) {
	t.Parallel()
	field := func(name string) string { return "page.send.values." + name }
	pin := w("SecurePinPad", obj{"length": 4}, obj{"semantics": obj{"label": "PIN"}}, on("onCompleted", set("page.pin", expr("event"))))
	rel := testPage{
		state: arr{entryOf("pin", "string", "")},
		forms: arr{obj{"name": "send", "fields": arr{formField("amount", rule("required", obj{"message": "How much?"})), formField("phone"), formField("iban"), formField("note")}}},
		root: w("FormScope", obj{"form": "send"}, slot("child", column(
			w("AmountInput", obj{"label": "Amount", "currency": "ETB"}, on("onChanged",
				obj{"action": "setState", "id": "write", "input": obj{"path": field("amount"), "value": expr("string(amount(event))")}, "next": "count"},
				obj{"action": "trackEvent", "id": "count", "input": obj{"name": "typed", "props": obj{"what": "amount", "sum": expr("string(amount(event))")}}},
			)),
			w("PhoneInput", obj{"label": "Phone", "region": "ET", "value": expr(field("phone"))}, writes("onChanged", field("phone"))),
			w("IbanInput", obj{"label": "IBAN", "value": expr(field("iban"))}, writes("onChanged", field("iban"))),
			fieldBox("note", "Note"),
			pin,
			txt(expr(strings.Join([]string{field("amount"), field("phone"), field("iban"), field("note"), "page.pin"}, ` + "/" + `))),
		))),
	}.release(t)
	h := shopHost(t)
	var runs []RunTrace
	p := call(t, rel, ConversationOptions{Host: h, Tracer: func(r RunTrace) { runs = append(runs, r) }}, Entry{Page: "detail", Identity: signedIn()})
	typed := []string{"12.50", "0911223344", "GB82WEST12345698765432", "rent"}
	for i, text := range typed {
		p.reply(screen.Reply{Kind: screen.ReplyText, Text: text})
		if err := p.again(); err != nil {
			t.Fatal(err)
		}
		if i == 0 {
			p.sees("Phone", "!How much?")
		}
	}
	p.sees("PIN")
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: "7391"})
	p.sees("12.50/+251911223344/GB82WEST12345698765432/rent/")
	data, err := p.c.Snapshot()
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(data), "12.50") || strings.Contains(string(data), "7391") {
		t.Errorf("the state must hold the amount and never the PIN: %s", data)
	}
	if len(runs) == 0 || !slices.ContainsFunc(h.events, func(e Event) bool { return e.Attributes["props.what"] == "amount" }) {
		t.Fatalf("%d traces and the events %v", len(runs), h.events)
	}
	for _, recorded := range []string{fmt.Sprintf("%+v", runs), fmt.Sprintf("%+v", h.events)} {
		for _, text := range []string{"12.5", "911223344", "GB82WEST", "7391"} {
			if strings.Contains(recorded, text) {
				t.Errorf("%s is recorded: %s", text, recorded)
			}
		}
	}
}
