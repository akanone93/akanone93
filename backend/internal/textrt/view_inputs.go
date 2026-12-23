// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/l10n"
	"github.com/nightCode42/plux3/backend/internal/l10n/calendar"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// input asks for a typed value (USSD-017).
type input struct {
	x *shown
	// kind is one of the registry's channel inputs.
	kind        string
	label, hint string
	optional    bool
	// secret values are never stored (ADR-0124): they are asked for last, and
	// what submits them runs in the same call.
	secret bool
	target *target
}

// target is where the value of an input goes: an entry of the state or a
// field of a form.
type target struct {
	scope *scopeState
	entry string
	form  *formModel
	field *fieldModel
}

// target finds where a widget's value lives: what its prop shows, or what
// its handlers write. A field of a form is preferred, for it has rules.
func (x *shown) target(prop string, events ...string) *target {
	var found *target
	consider := func(path []string) {
		if t := targetAt(x.env, path); t != nil && (found == nil || (found.field == nil && t.field != nil)) {
			found = t
		}
	}
	if p, ok := x.widget.Prop(prop); ok {
		if v := x.node.prop(p.ID); v != nil && v.program != nil && len(v.program.reads) == 1 {
			consider(v.program.reads[0])
		}
	}
	for _, event := range events {
		for _, h := range x.on(event) {
			for _, path := range writtenPaths(h.graph) {
				consider(strings.Split(path, "."))
			}
		}
	}
	return found
}

func targetAt(e evalEnv, path []string) *target {
	if len(path) < 2 { //nolint:mnd // A root and an entry.
		return nil
	}
	st := e.scope(path[0])
	rest := path[1:]
	if r := e.added(path[0]); r != nil && r.alias != nil {
		st, rest = r.alias.scope, append([]string{r.alias.form}, rest...)
	}
	if st == nil {
		return nil
	}
	if f := st.form(rest[0]); f != nil {
		if len(rest) != 3 || rest[1] != formValues || f.field(rest[2]) == nil {
			return nil
		}
		return &target{scope: st, form: f, field: f.field(rest[2])}
	}
	if d := st.entry(rest[0]); d == nil || d.computed != nil || len(rest) != 1 {
		return nil
	}
	return &target{scope: st, entry: rest[0]}
}

// writtenPaths are the state paths that the setState steps of a graph name.
func writtenPaths(g *graphModel) []string {
	set, _ := registry.LookupAction("setState")
	path, _ := set.Input("path")
	var out []string
	for _, st := range g.steps {
		if st.action != set.ID {
			continue
		}
		if text, ok := propOf(st.input, path.ID).value().(string); ok {
			out = append(out, text)
		}
	}
	return out
}

// optional reports whether the value may stay away.
func (t *target) optional() bool {
	return t != nil && t.field != nil && !slices.ContainsFunc(t.field.validators, func(v *validatorModel) bool {
		return v.kind == fbs.ValidatorKindRequired
	})
}

// touch lets the field's error show, as leaving the field does on a device.
func (t *target) touch() {
	if t == nil || t.field == nil {
		return
	}
	marks := t.scope.formPart(t.form, formTouched)
	marks[t.field.name] = true
	t.scope.setForm(t.form, pxl.Map{formTouched: marks})
}

// problem is the message of the field, empty when it is valid or was not
// touched yet.
func (t *target) problem() string {
	if t == nil || t.field == nil {
		return ""
	}
	text, _ := t.scope.formPart(t.form, formErrors)[t.field.name].(string)
	return text
}

// write sets the value where no handler of the widget does.
func (t *target) write(v pxl.Value, sensitive bool) error {
	if t.field != nil {
		return t.scope.writeFields(t.form, pxl.Map{t.field.name: v}, sensitive)
	}
	return t.scope.write(t.entry, v, sensitive)
}

// forget takes a secret out of the state again, so that the session is the
// same whether or not it went through a snapshot.
func (t *target) forget(s *Session) {
	if t == nil {
		return
	}
	if t.field == nil {
		if err := t.scope.reset(t.entry); err != nil {
			s.report(err)
		}
		return
	}
	name := t.field.name
	values, dirty, marks := t.scope.formPart(t.form, formValues), t.scope.formPart(t.form, formDirty), t.scope.formPart(t.form, formTouched)
	values[name], dirty[name], marks[name] = t.scope.defaultOf(t.form.name+"."+name, t.field.initial), false, false
	delete(t.scope.derived, t.form.name+"."+name)
	t.scope.setForm(t.form, pxl.Map{formValues: values, formDirty: dirty, formTouched: marks})
}

func changeEvents() []string {
	return []string{"onChanged", "onDateChanged", "onDateTimeChanged", "onSearch", "onCompleted", "onSelected"}
}

// inputOf asks for a typed value.
func (w *walker) inputOf(x *shown, kind string) {
	decoration := pxl.Map{}
	if p, ok := x.widget.Prop("decoration"); ok && p.Type == "InputDecoration" {
		decoration = x.object(p.Type, x.node.prop(p.ID))
	}
	hint := cmp.Or(field(decoration, "hintText"), x.str("placeholder"), x.str("hintText"), x.str("hint"))
	helper := field(decoration, "helperText")
	label := cmp.Or(x.ownLabel(), x.str("label"), field(decoration, "labelText"))
	if label == "" {
		label, hint = cmp.Or(x.spoken(), hint), ""
	}
	in := &input{x: x, kind: kind, label: label, hint: cmp.Or(helper, hint), target: x.target("value", changeEvents()...)}
	secretKind := kind == registry.InputPIN || kind == registry.InputSecret || kind == registry.InputOTP
	in.secret = secretKind || x.node.masked || x.val("obscureText") == true
	if t := in.target; t != nil {
		in.secret = in.secret || (t.field != nil && t.field.sensitive) || (t.entry != "" && t.scope.entry(t.entry).sensitive)
	}
	in.optional = !secretKind && (in.target == nil || in.target.field == nil || in.target.optional())
	if x.val("readOnly") == true || (x.has("enabled") && x.val("enabled") == false) || decoration["enabled"] == false {
		value := w.s.show(x.val("value"))
		if in.secret {
			value = strings.Repeat(maskSign, 4) //nolint:mnd // The same for every length.
		}
		w.addText(x, screen.BlockItem, row(label, value))
		return
	}
	w.add(x, &element{input: in})
	if picks := x.on("onSuggestionSelected"); len(picks) > 0 {
		list, _ := x.val("suggestions").(pxl.List)
		for _, v := range list {
			if text, ok := v.(string); ok {
				w.addOption(x, x.tap("suggestion:"+text, text, "onSuggestionSelected", text))
			}
		}
	}
}

// prompt is what the screen asks.
func (in *input) prompt() *screen.Prompt {
	s := in.x.walker.s
	p := &screen.Prompt{Kind: screen.PromptInput, Label: in.label, Input: in.kind, Hint: in.hint, Optional: in.optional}
	if in.kind == registry.InputPIN || in.kind == registry.InputSecret || (in.secret && in.kind == registry.InputText) {
		p.Kind = screen.PromptSecret
	}
	if p.Label == "" {
		p.Label = s.text(textValue)
	}
	if p.Hint == "" {
		p.Hint = in.limits()
	}
	if p.Hint == "" && in.optional {
		p.Hint = s.text(textOptional)
	}
	return p
}

// limits describes what may be typed.
func (in *input) limits() string {
	x, s := in.x, in.x.walker.s
	switch in.kind {
	case registry.InputAmount:
		return x.str("currency")
	case registry.InputDate:
		if x.enum("mode") == "time" {
			return s.text(textTimeHint)
		}
		return s.text(textDateHint)
	case registry.InputPIN:
		return s.text(textDigits, "n", strconv.Itoa(x.num("length")))
	case registry.InputOTP:
		if x.enum("alphabet") == "alphanumeric" {
			return s.text(textCharacters, "n", strconv.Itoa(x.num("length")))
		}
		return s.text(textDigits, "n", strconv.Itoa(x.num("length")))
	case registry.InputNumber:
		least, most, _ := in.bounds()
		return s.number(least) + "-" + s.number(most)
	default:
		return ""
	}
}

// send gives the page a value as the device's widget does: the widget's
// handler writes it, and only without one it goes where the prop points.
// Then the field counts as left. It is false when the value is refused by
// the field's rules or something else is shown now.
func (in *input) send(ctx context.Context, v pxl.Value) bool {
	x := in.x
	s := x.walker.s
	if event := x.firstOf(changeEvents()...); event != "" {
		x.fire(ctx, event, v, in.secret)
	} else if in.target != nil {
		if err := in.target.write(v, in.secret); err != nil {
			s.report(err)
		}
	}
	if s.top() != x.walker.page || s.asked() != nil {
		return false
	}
	x.fire(ctx, "onEditingComplete", nil, false)
	x.fire(ctx, "onChangeEnd", v, in.secret)
	in.target.touch()
	if in.target.problem() != "" {
		return false
	}
	x.fire(ctx, "onSubmitted", v, in.secret)
	x.fire(ctx, "onFieldSubmitted", v, in.secret)
	return true
}

// clear empties an optional input that had a value before, as deleting the
// text on a device does.
func (in *input) clear(ctx context.Context) {
	if text, _ := in.x.val("value").(string); text != "" {
		in.send(ctx, "")
	}
}

// read types what the person wrote. The second result says why it is
// refused, without repeating it.
func (in *input) read(text string) (pxl.Value, string) {
	text = latinDigits(strings.TrimSpace(text))
	x, s := in.x, in.x.walker.s
	if text == "" {
		return nil, s.text(textRequired)
	}
	switch in.kind {
	case registry.InputAmount:
		return in.readAmount(text)
	case registry.InputDate:
		return in.readDate(text)
	case registry.InputNumber:
		return in.readNumber(text)
	case registry.InputPhone:
		region := strings.ToUpper(cmp.Or(x.str("region"), regionOf(s.locale.tag)))
		if number, ok := phone.E164(text, region); ok {
			return number, ""
		}
		return nil, cmp.Or(x.str("invalidMessage"), s.deviceText("plux.phone.invalid"))
	case registry.InputIBAN:
		iban := strings.ToUpper(strings.ReplaceAll(text, " ", ""))
		if pxlCheck("isIban", iban) {
			return iban, ""
		}
		return nil, cmp.Or(x.str("invalidMessage"), s.deviceText("plux.iban.invalid"))
	case registry.InputPIN, registry.InputOTP:
		n, letters := x.num("length"), x.enum("alphabet") == "alphanumeric"
		wrong := func(r rune) bool {
			return (r < '0' || r > '9') && (!letters || ((r < 'a' || r > 'z') && (r < 'A' || r > 'Z')))
		}
		if len(text) != n || strings.ContainsFunc(text, wrong) {
			return nil, in.limits()
		}
		return text, ""
	default:
		return in.readText(text)
	}
}

func (in *input) readText(text string) (pxl.Value, string) {
	x, s := in.x, in.x.walker.s
	if most, ok := x.val("maxLength").(int64); ok && most > 0 && int64(utf8.RuneCountInString(text)) > most {
		return nil, s.deviceText("plux.validation.tooLong", "max", strconv.FormatInt(most, 10))
	}
	if x.widget.Type != "SearchAnchor" {
		return text, ""
	}
	// This widget only takes one of its suggestions.
	list, _ := x.val("suggestions").(pxl.List)
	var near []string
	for _, v := range list {
		option, _ := v.(string)
		if strings.EqualFold(option, text) {
			return option, ""
		}
		if strings.Contains(strings.ToLower(option), strings.ToLower(text)) {
			near = append(near, option)
		}
	}
	if len(near) == 1 {
		return near[0], ""
	}
	return nil, s.text(textNoMatch)
}

// readAmount reads an amount with a point or a comma before the fraction. A
// text that could also mean a grouped number is refused: 1,000 must never
// become one.
func (in *input) readAmount(text string) (pxl.Value, string) {
	x, s := in.x, in.x.walker.s
	currency, digits := x.str("currency"), 2
	if loc := s.formats(); loc != nil {
		digits = loc.CurrencyDigits(currency)
	}
	example := "1000"
	if digits > 0 {
		example += "." + "50000000"[:min(digits, 8)] //nolint:mnd // The length of the text.
	}
	refused := s.text(textAmount, "example", example)
	least, bounded := x.val("min").(pxl.Money)
	most, capped := x.val("max").(pxl.Money)
	d, fraction, ok := readDecimal(text)
	if !ok || fraction > digits || (fraction == 3 && strings.ContainsRune(text, groupSign(s.formats()))) {
		return nil, refused
	}
	if d.Sign() < 0 && (!bounded || least.Amount.Sign() >= 0) {
		return nil, refused
	}
	if (bounded && d.Cmp(least.Amount) < 0) || (capped && d.Cmp(most.Amount) > 0) {
		return nil, cmp.Or(x.str("rangeMessage"), s.deviceText("plux.amount.outOfRange"))
	}
	return pxl.Money{Amount: d, Currency: currency}, ""
}

// readDecimal reads digits with at most one point or comma among them, and
// says how many follow it.
func readDecimal(text string) (d decimal.Decimal, fraction int, ok bool) {
	plain := strings.Replace(text, ",", ".", 1)
	whole, rest, _ := strings.Cut(strings.TrimPrefix(plain, "-"), ".")
	other := func(r rune) bool { return r < '0' || r > '9' }
	if whole == "" || strings.ContainsFunc(whole, other) || strings.ContainsFunc(rest, other) || strings.HasSuffix(plain, ".") {
		return d, 0, false
	}
	d, err := decimal.Parse(plain)
	return d, len(rest), err == nil
}

// groupSign is what the language puts between thousands.
func groupSign(loc *l10n.Locale) rune {
	if loc == nil {
		return ','
	}
	out, err := loc.FormatNumber(l10n.DecimalFromInt(1234567), l10n.NumberOptions{}) //nolint:mnd // Any number with groups.
	if err != nil {
		return ','
	}
	for _, r := range out {
		if r < '0' || r > '9' {
			return r
		}
	}
	return ','
}

// bounds are the least and the greatest number and the distance between two
// allowed ones, zero for none.
func (in *input) bounds() (least, most, step decimal.Decimal) {
	x := in.x
	number := func(name string) decimal.Decimal { d, _ := decimalOf(x.val(name)); return d }
	least, most, step = number("min"), number("max"), number("step")
	if x.widget.Type == "RatingInput" {
		return decimal.FromInt64(1), most, decimal.FromInt64(1)
	}
	if n := x.num("divisions"); n > 0 {
		const places = 12
		if each, err := most.Sub(least).Div(decimal.FromInt64(int64(n)), places, decimal.HalfEven); err == nil {
			step = each
		}
	}
	return least, most, step
}

func (in *input) readNumber(text string) (pxl.Value, string) {
	x, s := in.x, in.x.walker.s
	least, most, step := in.bounds()
	d, _, ok := readDecimal(text)
	whole, isWhole := d.Int64()
	p, _ := x.widget.Prop("value")
	wantsInt := strings.HasPrefix(p.Type, "int")
	if !ok || d.Cmp(least) < 0 || d.Cmp(most) > 0 || (wantsInt && !isWhole) {
		return nil, s.text(textNumberBetween, "min", s.number(least), "max", s.number(most))
	}
	if step.Sign() > 0 && d.Cmp(most) != 0 && !onStep(d.Sub(least), step) {
		return nil, s.text(textNumberStep, "min", s.number(least), "max", s.number(most), "step", s.number(step))
	}
	if wantsInt {
		return whole, ""
	}
	return d.Float64(), ""
}

// onStep reports whether d is a whole number of steps, allowing for the
// rounding of a step such as a third.
func onStep(d, step decimal.Decimal) bool {
	n, err := d.Div(step, 0, decimal.HalfEven)
	if err != nil {
		return false
	}
	return d.Sub(n.Mul(step)).Abs().Cmp(decimal.New(1, 9)) < 0 //nolint:mnd // Far below any step a person types.
}

// readDate reads DD/MM/YYYY, or the eight digits alone, in the calendar of
// the widget or the app, or a time where the widget asks for one.
func (in *input) readDate(text string) (pxl.Value, string) {
	x, s := in.x, in.x.walker.s
	_, timed := x.widget.Event("onDateTimeChanged")
	mode := x.enum("mode")
	start, _ := x.val("initialDateTime").(pxl.DateTime)
	if timed && start == (pxl.DateTime{}) {
		_, offset := s.host.Now().Zone()
		start = pxl.DateTime{Millis: s.host.Now().UnixMilli(), Offset: int32(offset / secondsInMinute)} //nolint:gosec // Less than a day.
	}
	zone := time.FixedZone("", int(start.Offset)*secondsInMinute)
	at := time.UnixMilli(start.Millis).In(zone)
	clock := time.Duration(at.Hour())*time.Hour + time.Duration(at.Minute())*time.Minute
	if timed && mode == "time" {
		t, ok := readClock(text)
		if !ok {
			return nil, s.text(textTime)
		}
		day := time.Date(at.Year(), at.Month(), at.Day(), 0, 0, 0, 0, zone)
		return pxl.DateTime{Millis: day.Add(t).UnixMilli(), Offset: start.Offset}, ""
	}
	if date, typed, both := strings.Cut(text, " "); both && timed {
		t, ok := readClock(typed)
		if !ok {
			return nil, s.text(textTime)
		}
		text, clock = date, t
	}
	system, err := calendar.ForID(cmp.Or(x.enum("calendar"), s.rel.app.calendar, calendar.Gregorian))
	if err != nil {
		return nil, s.text(textDate)
	}
	day, ok := readDay(text, system)
	if !ok {
		return nil, s.text(textDate)
	}
	var v pxl.Value = day
	if timed {
		midnight := time.Unix(int64(day)*secondsInDay, 0).UTC()
		local := time.Date(midnight.Year(), midnight.Month(), midnight.Day(), 0, 0, 0, 0, zone).Add(clock)
		v = pxl.DateTime{Millis: local.UnixMilli(), Offset: start.Offset}
	}
	rule := &validatorModel{}
	rule.min = literalOf(x.val(map[bool]string{true: "minimumDate", false: "firstDate"}[timed]))
	rule.max = literalOf(x.val(map[bool]string{true: "maximumDate", false: "lastDate"}[timed]))
	if f := checkDates(rule, v); f != nil {
		limit := rule.min.value()
		if f.key == "aboveMax" {
			limit = rule.max.value()
		}
		return nil, s.deviceText("plux.validation."+f.key, "min", s.day(limit), "max", s.day(limit))
	}
	return v, ""
}

const (
	secondsInMinute = 60
	secondsInDay    = 24 * 60 * 60
)

func literalOf(v pxl.Value) *valueModel { return &valueModel{literal: v} }

// readClock reads HH:MM or HHMM.
func readClock(text string) (time.Duration, bool) {
	const hhmm = 4
	digits := strings.NewReplacer(":", "", ".", "").Replace(strings.TrimSpace(text))
	n, err := strconv.ParseUint(digits, 10, 16)
	hours, minutes := n/100, n%100
	if err != nil || len(digits) != hhmm || hours > 23 || minutes > 59 {
		return 0, false
	}
	return time.Duration(hours)*time.Hour + time.Duration(minutes)*time.Minute, true //nolint:gosec // Both are small.
}

func readDay(text string, system calendar.System) (pxl.Date, bool) {
	const ddmmyyyy = 8
	parts := strings.FieldsFunc(text, func(r rune) bool { return r == '/' || r == '-' || r == '.' })
	if len(parts) == 1 && len(text) == ddmmyyyy {
		parts = []string{text[:2], text[2:4], text[4:]}
	}
	if len(parts) != 3 || len(parts[0]) > 2 || len(parts[1]) > 2 || len(parts[2]) != 4 {
		return 0, false
	}
	var n [3]int
	for i, p := range parts {
		v, err := strconv.ParseUint(p, 10, 16)
		if err != nil {
			return 0, false
		}
		n[i] = int(v) //nolint:gosec // At most four digits.
	}
	jdn, err := system.ToJDN(calendar.Date{Year: n[2], Month: n[1], Day: n[0]})
	return pxl.Date(jdn - unixEpochJDN), err == nil
}

// latinDigits writes the digits of other scripts that phones type as those
// the parsers read.
func latinDigits(text string) string {
	return strings.Map(func(r rune) rune {
		for _, zero := range []rune{0x0660, 0x06F0, 0x0966, 0xFF10} {
			if r >= zero && r < zero+10 {
				return '0' + r - zero
			}
		}
		return r
	}, text)
}
