// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Verifies: USSD-017.
//
// Every kind of input takes what people type and refuses the rest with a
// line that says what to type; the refused text is never repeated.
func TestTypedValues_USSD_017(t *testing.T) {
	t.Parallel()
	type replies map[string]string // What is typed, and what is sent; empty when it is refused.
	for name, c := range map[string]struct {
		node  obj
		event string
		want  replies
	}{
		"amount": {w("AmountInput", obj{"label": "x", "currency": "ETB"}), "onChanged", replies{
			"1000": `{"amount":"1000","currency":"ETB"}`, "1000.5": `{"amount":"1000.5","currency":"ETB"}`, "1000,50": `{"amount":"1000.50","currency":"ETB"}`,
			"1,000": "", "1.000": "", "1,000.50": "", "-5": "", "5.": "", ".5": "", "1e3": "", "12 000": "", "٥٠": `{"amount":"50","currency":"ETB"}`,
		}},
		"yen": {w("AmountInput", obj{"label": "x", "currency": "JPY", "min": obj{"amount": "-10", "currency": "JPY"}}), "onChanged", replies{
			"100": `{"amount":"100","currency":"JPY"}`, "100.5": "", "-5": `{"amount":"-5","currency":"JPY"}`, "-11": "",
		}},
		"ethiopic date": {w("DualCalendarDatePicker", obj{"calendar": "ethiopic"}), "onChanged", replies{
			"01/01/2017": `"2024-09-11"`, "06132015": `"2023-09-11"`, "06/13/2016": "", "1-1-2017": `"2024-09-11"`,
		}},
		"date": {w("CalendarDatePicker", obj{"initialDate": "2026-01-15", "firstDate": "2026-01-10", "lastDate": "2026-01-20"}), "onDateChanged", replies{
			"10/01/2026": `"2026-01-10"`, "10.01.2026": `"2026-01-10"`, "20012026": `"2026-01-20"`, "09/01/2026": "", "21/01/2026": "", "2026/01/10": "", "10/01/26": "", "tomorrow": "", "aa/bb/cccc": "",
		}},
		"time": {w("CupertinoDatePicker", obj{"mode": "time", "initialDateTime": "2026-03-14T08:00:00+03:00"}), "onDateTimeChanged", replies{
			"17:45": `"2026-03-14T17:45:00+03:00"`, "0930": `"2026-03-14T09:30:00+03:00"`, "24:00": "", "9": "", "10:60": "",
		}},
		"date and time": {w("CupertinoDatePicker", obj{"mode": "dateAndTime", "maximumDate": "2026-12-31T23:59:00+03:00"}), "onDateTimeChanged", replies{
			"20/03/2026 17:45": `"2026-03-20T17:45:00+03:00"`, "20/03/2026": `"2026-03-20T09:30:00+03:00"`, "20/03/2026 25:00": "", "01/01/2027": "",
		}},
		"phone":      {w("PhoneInput", obj{"region": "ET"}), "onChanged", replies{"0911 22 33 44": `"+251911223344"`, "+251911223344": `"+251911223344"`, "12": ""}},
		"whole":      {w("RatingInput", obj{"max": 5}), "onChanged", replies{"1": "1", "5": "5", "0": "", "6": "", "2.5": ""}},
		"thirds":     {w("Slider", obj{"value": 0.0, "min": 0.0, "max": 1.0, "divisions": 3}), "onChanged", replies{"0": "0.0", "0.333333333333": "0.333333333333", "1": "1.0", "0.5": ""}},
		"letters":    {w("OtpInput", obj{"length": 4, "alphabet": "alphanumeric"}), "onCompleted", replies{"aB12": "secret", "aB1": "", "aB1!": ""}},
		"pin":        {w("SecurePinPad", obj{"length": 4}), "onCompleted", replies{"1234": "secret", "12345": "", "12a4": ""}},
		"secret":     {w("SecureTextField", obj{"label": "Password", "maxLength": 5}), "onChanged", replies{"ab c": "secret", "abcdef": ""}},
		"suggestion": {w("SearchAnchor", obj{"suggestions": arr{"Bole", "Kazanchis", "Kality"}}), "onSelected", replies{"bole": `"Bole"`, "kaz": `"Kazanchis"`, "ka": "", "x": ""}},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			for k, v := range on(c.event, says("taken")) {
				c.node[k] = v
			}
			c.node["semantics"] = obj{"label": "x"}
			rel := testPage{root: c.node}.release(t)
			for typed, want := range c.want {
				p := play(t, rel, sessionOptions{})
				s := p.typed(typed)
				got := strings.Join(p.r.fired, " ")
				if got != want {
					t.Errorf("%q sends %s, want %s", typed, got, want)
				}
				if refused := s.Error != ""; refused != (want == "") {
					t.Errorf("%q gives the error %q", typed, s.Error)
				}
				if len(typed) > 3 && strings.Contains(s.Error, typed) {
					t.Error("the error repeats what was typed")
				}
			}
			p := play(t, rel, sessionOptions{})
			if s := p.typed("  "); s.Error == "" {
				t.Error("an empty text was taken")
			}
		})
	}
}

// Verifies: USSD-017.
//
// Without a handler the value goes where the widget shows it from, and a
// locked input is a text.
func TestInputWithoutHandlers_USSD_017(t *testing.T) {
	t.Parallel()
	pg := testPage{
		state: arr{entryOf("", "word", "string", "old"), obj{"name": "key", "type": "string", "default": "", "sensitive": true}},
		forms: arr{obj{"name": "f", "fields": arr{formField("a", rule("length", obj{"max": 3}))}}},
		root: column(
			w("TextField", obj{"value": expr("page.word"), "decoration": obj{"labelText": "Word"}}),
			w("FormScope", obj{"form": "f"}, slot("child", w("TextField", obj{"value": expr("form.values.a"), "decoration": obj{"labelText": "A"}}))),
			w("SecureTextField", obj{"value": "x", "label": "Key"}, obj{"channels": obj{"ussd": obj{"label": "Secret key"}}}),
			w("TextField", obj{"value": expr("page.word"), "readOnly": true, "decoration": obj{"labelText": "Fixed"}}),
			txt(expr(`page.word + "/" + page.f.values.a`)),
		),
	}
	p := play(t, pg.release(t), sessionOptions{})
	p.again = true
	p.typed("new")
	wantPrompt(t, p.now, screen.PromptInput, "A")
	if s := p.typed("long"); s.Error == "" || !s.Prompt.Optional {
		t.Errorf("the form's rule was not applied\n%s", drawn(s))
	}
	p.typed("abc")
	wantPrompt(t, p.now, screen.PromptSecret, "Secret key")
	wantText(t, p.now, "Fixed: new|new/abc|What you type can be seen on the screen.")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	wantPrompt(t, p.now, screen.PromptInput, "A")
	// Leaving an input out empties it, as deleting the text does.
	p.reply(screen.Reply{Kind: screen.ReplySkip})
	p.typed("anything")
	wantText(t, p.now, "Fixed: new|new/")
	if len(p.r.fired) != 0 {
		t.Errorf("events %v without a handler", p.r.fired)
	}
}

// Verifies: CHN-003.
//
// Lists to choose from send what the device's widgets send.
func TestListsToChooseFrom_CHN_003(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		node       obj
		event      string
		pick, want string
		options    string
	}{
		"country":      {w("CountryPicker", obj{"value": "ET"}), "onSelected", "Kenya", `"KE"`, ""},
		"currency":     {w("CurrencyPicker", obj{"currencies": arr{"ETB", "USD"}}), "onSelected", "US Dollar", `"USD"`, "Ethiopian Birr|US Dollar"},
		"currencies":   {w("CurrencyPicker", nil), "onSelected", "Euro", `"EUR"`, ""},
		"sort":         {w("SortSheet", obj{"options": arr{obj{"id": "new", "label": "Newest"}, obj{"id": "old", "label": "Oldest"}}, "selected": "new"}), "onSelected", "Oldest", `"old"`, "Newest|Oldest"},
		"filter":       {w("FilterBar", obj{"filters": arr{obj{"id": "a", "label": "Open", "selected": true}, obj{"id": "b", "label": "Paid"}}}), "onToggle", "Paid", `{"id":"b","label":"Paid","selected":true}`, "Open|Paid|Finish"},
		"filter off":   {w("FilterBar", obj{"filters": arr{obj{"id": "a", "label": "Open", "selected": true}, obj{"id": "b", "label": "Paid"}}}), "onToggle", "Open", `{"id":"a","label":"Open","selected":false}`, "Open|Paid|Finish"},
		"autocomplete": {w("Autocomplete", obj{"options": arr{"Teff", "Wheat"}}), "onSelected", "Wheat", `"Wheat"`, "Teff|Wheat"},
		"wheel":        {w("CupertinoPicker", obj{"itemExtent": 32.0}, kids(txt("One"), txt("Two"))), "onSelectedItemChanged", "Two", "1", "One|Two"},
		"segments":     {w("CupertinoSlidingSegmentedControl", obj{"values": arr{"d", "w", "m"}, "groupValue": "d", "disabledChildren": arr{"m"}}, slot("segments", arr{txt("Day"), txt("Week"), txt("Month")})), "onValueChanged", "Week", `"w"`, "Day|Week"},
		"filter chip":  {w("FilterChip", obj{"selected": false}, slot("label", txt("Near"))), "onSelected", "Yes", "true", "Yes|No"},
		"choice chip":  {column(w("ChoiceChip", obj{"selected": true}, slot("label", txt("S"))), w("ChoiceChip", obj{"selected": false}, slot("label", txt("M")), on("onSelected", says("taken")))), "", "M", "true", "M"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			if c.event != "" {
				c.node["events"] = on(c.event, says("taken"))["events"]
				c.node["semantics"] = obj{"label": "Pick"}
			}
			p := play(t, testPage{root: c.node}.release(t), sessionOptions{})
			if c.options != "" {
				wantOptions(t, p.now, c.options)
			}
			p.choose(c.pick)
			if got := strings.Join(p.r.fired, " "); got != c.want {
				t.Errorf("the choice sends %s, want %s", got, c.want)
			}
			if strings.HasPrefix(name, "filter ") || name == "filter" {
				return
			}
			if p.now.Error != "" {
				t.Errorf("error %q", p.now.Error)
			}
		})
	}
}

// Verifies: USSD-017.
//
// The rules of a form are those of the device, in its order and with its
// texts; a rule that needs the server is left to the run.
func TestFormRules_USSD_017(t *testing.T) {
	t.Parallel()
	lit := func(v pxl.Value) *valueModel { return &valueModel{literal: v} }
	dec := func(s string) pxl.Value {
		d, ok := decimalOf(s)
		if !ok {
			t.Fatalf("%s is no decimal", s)
		}
		return d
	}
	s := startSession(t, openState(t), sessionOptions{})
	for name, c := range map[string]struct {
		rule  validatorModel
		value pxl.Value
		want  string
	}{
		"required":         {validatorModel{kind: fbs.ValidatorKindRequired}, "  ", "required"},
		"required list":    {validatorModel{kind: fbs.ValidatorKindRequired}, pxl.List{}, "required"},
		"required false":   {validatorModel{kind: fbs.ValidatorKindRequired}, false, ""},
		"absent":           {validatorModel{kind: fbs.ValidatorKindEmail}, "", ""},
		"short":            {validatorModel{kind: fbs.ValidatorKindLength, min: lit(int64(3))}, "ab", "tooShort"},
		"short in letters": {validatorModel{kind: fbs.ValidatorKindLength, max: lit(int64(3))}, "ሰላም", ""},
		"long list":        {validatorModel{kind: fbs.ValidatorKindLength, max: lit(int64(1))}, pxl.List{"a", "b"}, "tooLong"},
		"length of number": {validatorModel{kind: fbs.ValidatorKindLength, max: lit(int64(1))}, int64(12), ""},
		"below":            {validatorModel{kind: fbs.ValidatorKindRange, min: lit(dec("1.5"))}, int64(1), "belowMin"},
		"above":            {validatorModel{kind: fbs.ValidatorKindRange, max: lit(int64(2))}, 2.5, "aboveMax"},
		"no number":        {validatorModel{kind: fbs.ValidatorKindRange}, "two", "notANumber"},
		"in range":         {validatorModel{kind: fbs.ValidatorKindRange, min: lit(int64(1)), max: lit(int64(2))}, "1.5", ""},
		"decimals":         {validatorModel{kind: fbs.ValidatorKindDecimalPrecision, maxScale: 2, maxIntDigits: -1}, "1.234", "tooManyDecimals"},
		"zeros":            {validatorModel{kind: fbs.ValidatorKindDecimalPrecision, maxScale: 2, maxIntDigits: 3}, "100.5000", ""},
		"digits":           {validatorModel{kind: fbs.ValidatorKindDecimalPrecision, maxScale: -1, maxIntDigits: 2}, dec("123.4"), "tooManyDigits"},
		"not precise":      {validatorModel{kind: fbs.ValidatorKindDecimalPrecision}, "x", "notANumber"},
		"early":            {validatorModel{kind: fbs.ValidatorKindDateRange, min: lit(pxl.Date(10))}, pxl.Date(9), "belowMin"},
		"late":             {validatorModel{kind: fbs.ValidatorKindDateRange, max: lit(pxl.DateTime{Millis: 5})}, pxl.DateTime{Millis: 6}, "aboveMax"},
		"other kind":       {validatorModel{kind: fbs.ValidatorKindDateRange, max: lit(pxl.Date(5))}, "x", ""},
		"pattern":          {validatorModel{kind: fbs.ValidatorKindRegex, pattern: "^a+$"}, "b", "pattern"},
		"broken pattern":   {validatorModel{kind: fbs.ValidatorKindRegex, pattern: "("}, "b", "pattern"},
		"email":            {validatorModel{kind: fbs.ValidatorKindEmail}, "a@b", "email"},
		"good email":       {validatorModel{kind: fbs.ValidatorKindEmail}, "a@b.example", ""},
		"iban":             {validatorModel{kind: fbs.ValidatorKindIban}, "GB82WEST12345698765433", "iban"},
		"phone":            {validatorModel{kind: fbs.ValidatorKindPhone, region: "ET"}, "12", "phone"},
		"good phone":       {validatorModel{kind: fbs.ValidatorKindPhone, region: "ET"}, "0911223344", ""},
		"phone, no region": {validatorModel{kind: fbs.ValidatorKindPhone}, "0911223344", "phone"},
	} {
		got := ""
		if f := s.check(s.app.view(), &c.rule, c.value); f != nil {
			got = f.key
			if text := s.failureText(s.app.view(), &c.rule, *f); text == "" || strings.Contains(text, "plux.") {
				t.Errorf("%s: no text for %s", name, f.key)
			}
		}
		if got != c.want {
			t.Errorf("%s: %q, want %q", name, got, c.want)
		}
	}
}
