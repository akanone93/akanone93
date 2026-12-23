// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

func money(amount string) obj { return obj{"amount": amount, "currency": "ETB"} }

func entryOf(id, name string, typ string, def any) obj {
	return obj{"name": name, "type": typ, "default": def}
}

// mappingCases has a page for each mapping, with what a person replies.
func mappingCases() map[string]struct {
	page  testPage
	steps []string
} {
	type c = struct {
		page  testPage
		steps []string
	}
	return map[string]c{
		"text": {page: testPage{root: column(
			txt("Plain"),
			w("RichText", obj{"textSpan": obj{"text": "Rich ", "children": arr{obj{"text": "and nested"}}}}),
			w("SelectableText", obj{"data": "Selectable"}),
			w("Chip", nil, slot("label", txt("Chip"))),
			w("MoneyText", obj{"value": money("1234.50")}),
			w("MoneyText", obj{"value": money("5"), "signDisplay": "always", "display": "code"}),
			w("MaskedText", obj{"value": "4111 1111 1111 1234", "mask": "card"}),
			w("MaskedText", obj{"value": "0911223344"}),
			w("PriceTag", obj{"price": money("80"), "originalPrice": money("100")}),
			w("AccountCard", obj{"name": "Savings", "maskedNumber": "•••• 4321", "balance": money("250")}),
			w("PaymentCard", obj{"maskedNumber": "•••• 1111", "holder": "Test Person", "expiry": "12/28", "brand": "visa"}),
			w("TransactionListItem", obj{"title": "Shop", "amount": money("-20"), "date": "2026-03-14T08:00:00+03:00", "status": "pending", "statusLabel": "Waiting"}),
			w("ProfileHeader", obj{"name": "Test Person", "subtitle": "Member"}),
			w("RatingBar", obj{"value": 4.5, "max": 5}),
			w("Checkbox", obj{"value": true}, obj{"semantics": obj{"label": "Active"}}),
			w("ListTile", nil, slot("title", txt("Branch")), slot("subtitle", txt("Bole"))),
		)}},
		"text-lists": {page: testPage{root: column(
			w("CartSummary", obj{"lines": arr{obj{"label": "Coffee", "amount": money("60")}}, "subtotal": money("60"), "tax": money("9"), "total": money("69")}, on("onCheckout", says("checkout"))),
			w("StatusTimeline", obj{"steps": arr{obj{"label": "Ordered", "state": "done", "detail": "09:00"}, obj{"label": "Sent", "state": "current"}, obj{"label": "Arrived"}}}),
			w("DataTable", obj{"columns": arr{obj{"label": "Day"}, obj{"label": "Buy"}, obj{"label": "Sell"}}, "rows": arr{arr{"Monday", "50", "51"}, arr{"Tuesday", "52", "53"}}}),
			w("BarChart", obj{"title": "Spending", "labels": arr{"Jan", "Feb"}, "series": arr{obj{"name": "2026", "values": arr{10.0, 30.0}}}}),
			w("PieChart", obj{"title": "Shares", "slices": arr{obj{"label": "Food", "value": 3.0}, obj{"label": "Rent", "value": 1.0}}}),
			w("ExpansionTile", nil, slot("title", txt("More about it")), slot("children", arr{txt("Inside")})),
			w("EmptyState", obj{"title": "Nothing yet", "message": "Come back"}, slot("action", w("FilledButton", nil, label("Start"), on("onPressed", says("start"))))),
			w("PromoBanner", obj{"title": "Offer", "subtitle": "Half price", "ctaLabel": "See it"}, on("onTap", says("offer"))),
			w("ProductCard", obj{"title": "Teff", "price": "90", "addToCartLabel": "Add"}, on("onTap", says("teff")), on("onAddToCart", says("added"))),
			w("CountdownTimer", obj{"endsAt": "2026-03-15T10:31:05+03:00"}),
			w("LiveEtaCard", obj{"title": "Courier", "etaMinutes": 7, "status": "On the way"}),
		)}, steps: []string{"Checkout", "Start", "See it", "Add: Teff"}},
		"paged-text": {page: testPage{root: column(
			w("MarkdownView", obj{"source": "# Terms\n\nBe **kind** to\nothers.\n\n- One\n- [Two](https://a.example/two)\n\n---\n> Quoted \\*star"}),
			w("TermsViewer", obj{"source": "## Rules\nNone.", "version": "v2", "acceptLabel": "I agree"}, on("onAccepted", says(expr(`"accepted " + event`)))),
		)}, steps: []string{"I agree"}},
		"title": {page: testPage{title: "", root: w("Scaffold", nil,
			slot("appBar", w("AppBar", nil, slot("title", txt("From the bar")), slot("actions", arr{
				w("IconButton", obj{"tooltip": "Help"}, slot("icon", w("Icon", obj{"icon": obj{"name": "help"}})), on("onPressed", says("help"))),
			}))),
			slot("body", column(txt("Body"), w("CupertinoNavigationBar", nil, slot("middle", txt("Second bar"))))),
		)}, steps: []string{"Help"}},
		"option": {page: testPage{root: column(
			w("FilledButton", nil, label("Pay"), on("onPressed", says("pay"))),
			w("TextButton", nil, label("No handler")),
			w("ListTile", nil, slot("title", txt("Account")), slot("subtitle", txt("Savings")), slot("trailing", txt("250")), on("onTap", says("account"))),
			w("IconButton", nil, slot("icon", w("Icon", obj{"icon": obj{"name": "close"}, "semanticLabel": "Dismiss"})), on("onPressed", says("dismiss"))),
			w("InkWell", nil, slot("child", column(txt("Card"), txt("Details"))), on("onTap", says("card"))),
			w("GestureDetector", nil, slot("child", column(txt("Outer"), w("TextButton", nil, label("Inner"), on("onPressed", says("inner"))))), on("onTap", says("outer")), obj{"semantics": obj{"label": "Open outer"}}),
			w("InputChip", obj{"selected": true}, slot("label", txt("Chip")), on("onSelected", says(expr(`"chip " + string(event)`)))),
			w("OutlinedButton", nil, label("Long name"), on("onPressed", says("short")), ussd(obj{"label": "Short"})),
			w("BackButton", nil, on("onPressed", says("left"))),
			w("ElevatedButton", nil, slot("child", w("SizedBox", nil)), on("onPressed", says("silent"))),
		)}, steps: []string{"Pay", "Account: Savings, 250", "Dismiss", "Card Details", "Inner", "Open outer", "Chip", "Short", "Back"}},
		"menu": {page: testPage{state: arr{entryOf("", "tab", "int", 1)}, root: w("Scaffold", nil,
			slot("body", column(
				w("PopupMenuButton", obj{"items": arr{obj{"value": "edit", "label": "Edit"}, obj{"value": "gone", "label": "Gone", "enabled": false}}}, on("onSelected", says(expr(`"menu " + event`)))),
				w("SettingsList", obj{"sections": arr{obj{"title": "Profile", "count": 1}, obj{"title": "Safety", "count": 1}}}, kids(
					w("ListTile", nil, slot("title", txt("Name")), on("onTap", says("name"))),
					w("ListTile", nil, slot("title", txt("PIN")), on("onTap", says("pin"))),
				)),
			)),
			slot("bottomNavigationBar", w("NavigationBar", obj{"selectedIndex": expr("page.tab"), "destinations": arr{obj{"icon": obj{"name": "home"}, "label": "Home"}, obj{"icon": obj{"name": "star"}, "label": "Stars"}}},
				on("onDestinationSelected", set("page.tab", expr("event"))))),
		)}, steps: []string{"Edit", "PIN", "Home"}},
		"choice": {page: testPage{state: arr{
			entryOf("", "size", "string", "m"), entryOf("", "news", "bool", false), entryOf("", "plan", "string", ""), entryOf("", "terms", "bool", false),
		}, root: column(
			txt("Which size?"),
			w("RadioListTile", obj{"value": "s", "groupValue": expr("page.size")}, slot("title", txt("Small")), writesText("onChanged", "page.size")),
			w("RadioListTile", obj{"value": "m", "groupValue": expr("page.size")}, slot("title", txt("Medium")), writesText("onChanged", "page.size")),
			w("RadioListTile", obj{"value": "l", "groupValue": expr("page.size")}, slot("title", txt("Large")), writesText("onChanged", "page.size")),
			w("Row", nil, kids(w("Checkbox", obj{"value": expr("page.news")}, on("onChanged", set("page.news", expr("event ?? false")))), txt("Send me news"))),
			w("SegmentedButton", obj{"segments": arr{obj{"value": "day", "label": "Day"}, obj{"value": "week", "label": "Week"}}, "selected": arr{"day"}, "multiSelectionEnabled": true}, on("onSelectionChanged", says("days"))),
			w("DropdownMenu", obj{"dropdownMenuEntries": arr{obj{"value": "a", "label": "Basic"}, obj{"value": "b", "label": "Plus"}}, "initialSelection": expr("page.plan")}, slot("label", txt("Plan")), writesText("onSelected", "page.plan")),
			w("ConsentCheckbox", obj{"value": expr("page.terms"), "label": "I accept", "documentVersion": "v3"}, on("onChanged", set("page.terms", expr("event ?? false"))), on("onAccepted", says(expr(`"accepted " + event`)))),
			txt(expr(`page.size + " " + string(page.news) + " " + page.plan`)),
		)}, steps: []string{"Large", "Yes", "Week", "Finish", "Plus", "Yes"}},
		"pin-step": {page: testPage{root: column(
			txt("Protected"),
			w("BiometricButton", obj{"reason": "Show the balance", "label": "Show"}, on("onSuccess", says("shown"))),
			w("BiometricButton", obj{"reason": "Show the card", "label": "Card"}, on("onSuccess", says("card"))),
		)}, steps: []string{"Show", "!9999", "!0000", "!1234", "Card"}},
		"input": {page: testPage{state: arr{
			entryOf("", "sum", "money?", nil), entryOf("", "born", "date?", nil), entryOf("", "phone", "string", ""), entryOf("", "iban", "string", ""),
			entryOf("", "n", "int", 1), entryOf("", "share", "double", 0.25), entryOf("", "name", "string", ""),
		}, root: column(
			txt("Send money"),
			w("AmountInput", obj{"label": "Amount", "currency": "ETB", "value": expr("page.sum"), "min": money("10"), "max": money("5000")}, writes("onChanged", "page.sum")),
			txt("Then the rest"),
			w("DualCalendarDatePicker", obj{"value": expr("page.born"), "calendar": "gregorian", "firstDate": "1950-01-01", "lastDate": "2026-01-01"}, obj{"semantics": obj{"label": "Born on"}}, writes("onChanged", "page.born")),
			w("PhoneInput", obj{"label": "Phone", "value": expr("page.phone"), "region": "ET"}, writes("onChanged", "page.phone")),
			w("IbanInput", obj{"label": "IBAN", "value": expr("page.iban")}, writes("onChanged", "page.iban")),
			w("QuantityStepper", obj{"value": expr("page.n"), "min": 1, "max": 9, "step": 2}, obj{"semantics": obj{"label": "Tickets"}}, writes("onChanged", "page.n")),
			w("Slider", obj{"value": expr("page.share"), "max": 1.0, "divisions": 4}, obj{"semantics": obj{"label": "Share"}}, writes("onChanged", "page.share")),
			w("TextField", obj{"value": expr("page.name"), "decoration": obj{"labelText": "Name", "helperText": "As on your card"}}, writes("onChanged", "page.name"), on("onSubmitted", says(expr(`"hello " + event`)))),
			w("TextField", obj{"value": "fixed", "readOnly": true, "decoration": obj{"labelText": "Branch"}}),
			w("OtpInput", obj{"length": 6}, obj{"semantics": obj{"label": "Code"}}, on("onCompleted", says("code taken"))),
			txt(expr(`string(page.n) + " " + string(page.share) + " " + page.phone + " " + page.iban`)),
		)}, steps: []string{
			"!abc", "!1,000", "!9", "!5000,01", "!1000,50", "!32/01/2000", "!01/01/2027", "!29022000", "!12", "!0911 22 33 44", "!GB82 WEST 1234 5698 7654 33", "!gb82 west 1234 5698 7654 32",
			"!11", "!2", "!3", "!0.3", "!0.75", "!Abebe", "!12345", "!12345a", "!123456",
		}},
		"screen-tabs": {page: testPage{root: column(
			w("TabBarView", obj{"index": 0}, kids(txt("First tab"), txt("Second tab")), on("onIndexChanged", says(expr(`"tab " + string(event)`)))),
		)}, steps: []string{"Next", "Back"}},
		"screen-tab-bar": {page: testPage{state: arr{entryOf("", "tab", "int", 0)}, root: column(
			w("TabBar", obj{"tabs": arr{obj{"label": "Chats"}, obj{"label": "Calls"}}, "selectedIndex": expr("page.tab")}, writes("onTap", "page.tab")),
			w("TabBarView", obj{"index": expr("page.tab")}, kids(txt("First tab"), txt("Second tab"))),
		)}, steps: []string{"Calls", "Chats"}},
		"screen-stepper": {page: testPage{state: arr{entryOf("", "step", "int", 0)}, root: column(
			w("Stepper", obj{"currentStep": expr("page.step"), "steps": arr{obj{"title": "Address"}, obj{"title": "Payment", "subtitle": "Card"}}}, kids(txt("Where to?"), txt("How to pay?")),
				on("onStepContinue", set("page.step", 1)), on("onStepCancel", set("page.step", 0))),
		)}, steps: []string{"Next", "Back"}},
		"screen-stepper-steps": {page: testPage{state: arr{entryOf("", "step", "int", 0)}, root: column(
			w("Stepper", obj{"currentStep": expr("page.step"), "controls": "none", "steps": arr{obj{"title": "Address"}, obj{"title": "Payment"}}}, kids(txt("Where to?"), txt("How to pay?")), writes("onStepTapped", "page.step")),
		)}, steps: []string{"Payment", "Address"}},
		"screen-pager": {page: testPage{root: column(
			w("OnboardingPager", nil, kids(txt("Welcome"), txt("Ready")), on("onDone", says("done")), on("onPageChanged", says(expr(`"page " + string(event)`)))),
		)}, steps: []string{"Next", "Done"}},
	}
}

// Verifies: CHN-003.
// Verifies: USSD-015.
//
// TestMappingsMatchTheirGoldenFiles_USSD_015 shows a page of each mapping
// and chooses from it. A reply that begins with ! is typed.
func TestMappingsMatchTheirGoldenFiles_USSD_015(t *testing.T) {
	t.Parallel()
	for name, c := range mappingCases() {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p := play(t, c.page.release(t), sessionOptions{})
			shown := []json.RawMessage{json.RawMessage(drawn(p.now))}
			for _, step := range c.steps {
				if step[0] == '!' {
					p.reply(screen.Reply{Kind: screen.ReplySecret, Text: step[1:]})
				} else {
					p.choose(step)
				}
				shown = append(shown, json.RawMessage(drawn(p.now)))
			}
			problems := []string{}
			for _, err := range p.s.takeProblems() {
				problems = append(problems, err.Error())
			}
			golden(t, name, obj{"screens": shown, "events": p.r.fired, "problems": problems})
		})
	}
}
