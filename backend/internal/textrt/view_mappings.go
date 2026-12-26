// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/l10n"
	"github.com/nightCode42/plux3/backend/internal/l10n/calendar"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// maskSign hides a character of a value. A device draws bullets, which are
// not in the GSM alphabet: one of them would halve what fits on a screen.
const maskSign = "*"

// unixEpochJDN is the Julian day number of day 0 of a PXL date.
const unixEpochJDN = 2440588

// formats is what the session writes numbers, amounts and dates with.
func (s *Session) formats() *l10n.Locale {
	if loc := s.rel.app.formats(s.locale.tag); loc != nil {
		return loc
	}
	loc, err := l10n.Load(fallbackLocale)
	if err != nil {
		return nil
	}
	return loc
}

// money writes an amount in the session's language. sign is a value of
// SignDisplay.
func (s *Session) money(v pxl.Value, display, sign string) string {
	m, ok := v.(pxl.Money)
	if !ok {
		return ""
	}
	negative := m.Amount.Sign() < 0
	if sign == "never" && negative {
		m.Amount = m.Amount.Neg()
	}
	how := l10n.DisplaySymbol
	switch display {
	case "narrowSymbol":
		how = l10n.DisplayNarrow
	case "code":
		how = l10n.DisplayCode
	}
	text := m.Currency + " " + m.Amount.String()
	if loc := s.formats(); loc != nil {
		if d, err := l10n.ParseDecimal(m.Amount.String()); err == nil {
			if out, err := loc.FormatMoney(d, m.Currency, l10n.MoneyOptions{Display: how}); err == nil {
				text = out
			}
		}
	}
	if !negative && (sign == "always" || (sign == "exceptZero" && !m.Amount.IsZero())) {
		return "+" + text
	}
	return text
}

// number writes an int, a double or a decimal.
func (s *Session) number(v pxl.Value) string {
	d, ok := decimalOf(v)
	if !ok {
		return ""
	}
	if loc := s.formats(); loc != nil {
		if x, err := l10n.ParseDecimal(d.String()); err == nil {
			if out, err := loc.FormatNumber(x, l10n.NumberOptions{}); err == nil {
				return out
			}
		}
	}
	return d.String()
}

// day writes a date, or the date of a time, in the app's calendar.
func (s *Session) day(v pxl.Value) string {
	const secondsPerMinute, millisPerDay = 60, 24 * 60 * 60 * 1000
	var days int64
	switch x := v.(type) {
	case pxl.Date:
		days = int64(x)
	case pxl.DateTime:
		local := x.Millis + int64(x.Offset)*secondsPerMinute*1000
		days = local / millisPerDay
		if local%millisPerDay < 0 {
			days--
		}
	default:
		return ""
	}
	system, err := calendar.ForID(cmp.Or(s.rel.app.calendar, calendar.Gregorian))
	loc := s.formats()
	if err == nil && loc != nil {
		at := calendar.FormatInput(system, int(days)+unixEpochJDN, 0, 0, 0)
		if out, err := loc.FormatDate(at, system.ID(), l10n.DateOptions{DateStyle: "medium"}); err == nil {
			return out
		}
	}
	return fmt.Sprint(pxl.ToJSON(nil, pxl.Date(days)))
}

// show writes any value of an input that cannot be changed.
func (s *Session) show(v pxl.Value) string {
	switch x := v.(type) {
	case string:
		return x
	case pxl.Money:
		return s.money(x, "", "")
	case int64, float64, decimal.Decimal:
		return s.number(x)
	case pxl.Date, pxl.DateTime:
		return s.day(x)
	default:
		return ""
	}
}

// titleBar shows an app bar: its title, then what else is in it.
func (w *walker) titleBar(x *shown) {
	name := "title"
	if _, middle := x.widget.Slot("middle"); middle {
		name = "middle"
	}
	texts, rest := w.inner(x, name)
	if title := cmp.Or(x.ownLabel(), strings.Join(texts, " ")); title != "" {
		w.add(x, &element{title: title})
	}
	w.out = append(w.out, rest...)
	w.everything(x, name)
}

// composite shows the texts and amounts of a widget in the order of its
// descriptor, formatted as the device does.
func (w *walker) composite(x *shown) {
	if x.node.masked {
		w.addText(x, screen.BlockText, strings.Repeat(maskSign, 4)) //nolint:mnd // The same for every length.
		return
	}
	if kind, text, only := x.textOf(); only {
		w.addText(x, kind, text)
		return
	}
	s := w.s
	switch x.widget.Type {
	case "Chip":
		texts, rest := w.inner(x, "label")
		w.addText(x, screen.BlockText, strings.Join(texts, " "))
		w.out = append(w.out, rest...)
	case "TransactionListItem":
		w.tappable(x, "onTap", row(x.str("title"), x.str("subtitle"), s.money(x.val("amount"), "", "always"),
			cmp.Or(x.str("statusLabel"), x.enum("status")), s.day(x.val("date"))), "")
	case "CartSummary":
		w.cart(x)
	case "StatusTimeline":
		w.timeline(x)
	case "ProductCard":
		title := x.str("title")
		w.tappable(x, "onTap", row(title, s.withOriginal(x.str("price"), x.str("originalPrice"), ""), x.str("badge")), "")
		if len(x.on("onAddToCart")) > 0 {
			w.addOption(x, x.tap("add", x.str("addToCartLabel")+": "+title, "onAddToCart", nil))
		}
	case "ProfileHeader":
		w.addText(x, screen.BlockText, x.str("name"), x.str("subtitle"))
		w.slot(x, "actions")
	case "PromoBanner":
		w.tappable(x, "onTap", row(x.str("title"), x.str("subtitle")), x.str("ctaLabel"))
	case "EmptyState", "ErrorState":
		w.placeholder(x)
	case "ExpansionTile":
		texts, rest := w.inner(x, "title")
		details, more := w.inner(x, "subtitle", "trailing")
		w.addText(x, screen.BlockHeading, row(strings.Join(texts, " "), details...))
		w.out = append(w.out, slices.Concat(rest, more)...)
		w.slot(x, "children")
	case "MaterialBanner":
		w.everything(x)
	case "DataTable":
		w.table(x)
	case "BarChart":
		w.addText(x, screen.BlockHeading, x.str("title"))
		for _, m := range x.objects("series") {
			w.addText(x, screen.BlockItem, s.seriesText(x.str("summaryTemplate"), m))
		}
	case "PieChart":
		w.pie(x)
	default:
		w.refuse(x)
	}
}

// textOf is what a widget says that is one text and nothing else.
func (x *shown) textOf() (kind screen.BlockKind, text string, only bool) {
	s := x.walker.s
	amount := func(name string) string { return s.money(x.val(name), "", "") }
	switch x.widget.Type {
	case "Text", "SelectableText":
		return screen.BlockText, x.str("data"), true
	case "RichText":
		span, _ := x.widget.Prop("textSpan")
		return screen.BlockText, spanText(x.object("TextSpan", x.node.prop(span.ID))), true
	case "MoneyText":
		return screen.BlockText, s.money(x.val("value"), x.enum("display"), x.enum("signDisplay")), true
	case "MaskedText":
		return screen.BlockText, mask(x.str("value"), x.enum("mask"), max(0, x.num("visibleDigits"))), true
	case "PriceTag":
		return screen.BlockText, s.withOriginal(amount("price"), amount("originalPrice"), x.str("wasLabel")), true
	case "AccountCard":
		return screen.BlockItem, row(x.str("name")+" "+dots(x.str("maskedNumber")), amount("balance")), true
	case "PaymentCard":
		brand := ""
		if name := x.enum("brand"); name != "other" {
			brand = strings.ToUpper(name) + " "
		}
		return screen.BlockItem, row(brand+dots(x.str("maskedNumber")), x.str("expiry"), x.str("holder")), true
	case "LiveEtaCard":
		eta := ""
		if x.val("etaMinutes") != nil {
			eta = strconv.Itoa(x.num("etaMinutes")) + " " + x.str("minutesLabel")
		}
		return screen.BlockText, row(x.str("title"), eta, x.str("status")), true
	case "RatingBar":
		return screen.BlockText, row(x.str("semanticLabel"), s.number(x.val("value"))+" "+x.str("ofLabel")+" "+strconv.Itoa(x.num("max"))), true
	case "CountdownTimer":
		return screen.BlockText, s.countdown(x.val("endsAt"), x.enum("format")), true
	default:
		return screen.BlockText, "", false
	}
}

// tappable shows a composite as an option when it can be tapped, else as a
// text. A label for the option of its own keeps the text above it.
func (w *walker) tappable(x *shown, event, text, label string) {
	if len(x.on(event)) == 0 {
		w.addText(x, screen.BlockItem, text)
		return
	}
	if label != "" {
		w.addText(x, screen.BlockText, text)
		text = label
	}
	w.addOption(x, x.tap("", text, event, nil))
}

// placeholder says what stands in for content that is empty or failed, and
// offers the way on.
func (w *walker) placeholder(x *shown) {
	w.addText(x, screen.BlockText, x.str("title"), x.str("message"))
	if len(x.on("onRetry")) > 0 && x.str("retryLabel") != "" {
		w.addOption(x, x.tap("retry", x.str("retryLabel"), "onRetry", nil))
	}
	w.slot(x, "action")
}

func (s *Session) withOriginal(price, original, was string) string {
	if original == "" {
		return price
	}
	return price + ", " + cmp.Or(was, s.deviceText("plux.price.was")) + " " + original
}

func (w *walker) cart(x *shown) {
	s := w.s
	var lines []string
	for _, m := range x.objects("lines") {
		lines = append(lines, row(field(m, "label"), s.money(m["amount"], "", "")))
	}
	for _, name := range []string{"subtotal", "tax", "total"} {
		if amount := s.money(x.val(name), "", ""); amount != "" {
			lines = append(lines, row(cmp.Or(x.str(name+"Label"), s.deviceText("plux.cart."+name)), amount))
		}
	}
	w.addText(x, screen.BlockItem, lines...)
	if len(x.slotNodes("checkout")) > 0 {
		w.slot(x, "checkout")
	} else if len(x.on("onCheckout")) > 0 {
		w.addOption(x, x.tap("checkout", cmp.Or(x.str("checkoutLabel"), s.deviceText("plux.cart.checkout")), "onCheckout", nil))
	}
}

// timeline writes the state of each step, which a device shows as a sign.
func (w *walker) timeline(x *shown) {
	states := map[string]viewText{"done": textStepDone, "current": textStepCurrent, "failed": textStepFailed}
	var lines []string
	for _, m := range x.objects("steps") {
		state, known := states[enumName("TimelineStepState", m["state"])]
		if !known {
			state = textStepPending
		}
		lines = append(lines, row(field(m, "label")+" ("+w.s.text(state)+")", field(m, "detail")))
	}
	w.addText(x, screen.BlockItem, lines...)
}

// table writes a row as its first cell and the others under their column's
// name.
func (w *walker) table(x *shown) {
	columns := x.objects("columns")
	rows, _ := x.val("rows").(pxl.List)
	var lines []string
	for _, r := range rows {
		cells, _ := r.(pxl.List)
		var first string
		var others []string
		for i, c := range cells {
			text, _ := c.(string)
			switch {
			case i == 0:
				first = text
			case i < len(columns) && text != "":
				others = append(others, field(columns[i], "label")+" "+text)
			}
		}
		lines = append(lines, row(first, others...))
	}
	w.addText(x, screen.BlockItem, lines...)
}

// seriesText fills the template a device reads a chart out with.
func (s *Session) seriesText(template string, m pxl.Map) string {
	values, _ := m["values"].(pxl.List)
	args := []string{"name", field(m, "name"), "count", strconv.Itoa(len(values))}
	first, last, least, most := decimal.Decimal{}, decimal.Decimal{}, decimal.Decimal{}, decimal.Decimal{}
	for i, v := range values {
		d, _ := decimalOf(v)
		if i == 0 {
			first, least, most = d, d, d
		}
		last = d
		if d.Cmp(least) < 0 {
			least = d
		}
		if d.Cmp(most) > 0 {
			most = d
		}
	}
	return fillText(template, append(args, "first", s.number(first), "last", s.number(last), "min", s.number(least), "max", s.number(most))...)
}

func (w *walker) pie(x *shown) {
	const hundred = 100
	w.addText(x, screen.BlockHeading, x.str("title"))
	slicesOf := x.objects("slices")
	total := decimal.Decimal{}
	for _, m := range slicesOf {
		d, _ := decimalOf(m["value"])
		total = total.Add(d)
	}
	var lines []string
	for _, m := range slicesOf {
		d, _ := decimalOf(m["value"])
		percent, err := d.Mul(decimal.FromInt64(hundred)).Div(total, 0, decimal.HalfUp)
		if err != nil {
			percent = decimal.Decimal{}
		}
		lines = append(lines, fillText(x.str("summaryTemplate"), "label", field(m, "label"), "value", w.s.number(d), "percent", percent.String()))
	}
	w.addText(x, screen.BlockItem, lines...)
}

// countdown writes the time that is left when the screen is made.
func (s *Session) countdown(ends pxl.Value, format string) string {
	const hoursPerDay, minutesPerHour, secondsPerMinute = 24, 60, 60
	at, ok := ends.(pxl.DateTime)
	if !ok {
		return ""
	}
	left := max(0, time.Duration(at.Millis-s.host.Now().UnixMilli())*time.Millisecond)
	seconds := int64((left + time.Second - 1) / time.Second)
	minutes, seconds := seconds/secondsPerMinute, seconds%secondsPerMinute
	hours, minutes := minutes/minutesPerHour, minutes%minutesPerHour
	days := ""
	if format != "hms" {
		if n := hours / hoursPerDay; n > 0 || format == "dhms" {
			days = s.deviceText("plux.countdown.days", "n", strconv.FormatInt(n, 10)) + " "
		}
		hours %= hoursPerDay
	}
	return fmt.Sprintf("%s%02d:%02d:%02d", days, hours, minutes, seconds)
}

// mask hides all digits but the last ones, as MaskedText does; a custom
// mask hides every character.
func mask(value, kind string, visible int) string {
	if kind == "card" {
		value = strings.ReplaceAll(value, " ", "")
	}
	plain := []rune(value)
	hides := func(r rune) bool { return kind == "custom" || (r >= '0' && r <= '9') }
	left := 0
	for _, r := range plain {
		if hides(r) {
			left++
		}
	}
	all := left
	var out strings.Builder
	for i, r := range plain {
		if kind == "card" && i > 0 && i%4 == 0 {
			out.WriteByte(' ')
		}
		if hides(r) {
			// With no more than the visible digits there is nothing to hide,
			// as on a device.
			if all > visible && left > visible {
				out.WriteString(maskSign)
			} else {
				out.WriteRune(r)
			}
			left--
			continue
		}
		out.WriteRune(r)
	}
	return out.String()
}

// dots writes the bullets of a number that comes masked already with a sign
// of the GSM alphabet.
func dots(number string) string {
	return strings.NewReplacer("•", maskSign, "●", maskSign).Replace(number)
}

func spanText(span pxl.Map) string {
	out, _ := span["text"].(string)
	children, _ := span["children"].(pxl.List)
	for _, c := range children {
		if m, ok := c.(pxl.Map); ok {
			out += spanText(m)
		}
	}
	return out
}

// document shows a Markdown text without its marks.
func (w *walker) document(x *shown) {
	w.add(x, &element{text: plainMarkdown(x.str("source"))})
	if len(x.on("onAccepted")) > 0 {
		w.addOption(x, x.tap("accept", x.str("acceptLabel"), "onAccepted", x.str("version")))
	}
}

// plainMarkdown gives the paragraphs, headings and items of a Markdown text.
// Marks for emphasis go, and a link keeps its text and its address.
func plainMarkdown(source string) []screen.Block {
	var out []screen.Block
	open := false // A line goes on with the paragraph before it.
	for _, line := range strings.Split(source, "\n") {
		text := strings.TrimSpace(line)
		kind := screen.BlockText
		switch {
		case text == "" || strings.Trim(text, "-*_= ") == "":
			open = false
			continue
		case strings.HasPrefix(text, "#"):
			kind, text = screen.BlockHeading, strings.TrimLeft(text, "# ")
		case strings.HasPrefix(text, "- ") || strings.HasPrefix(text, "* ") || strings.HasPrefix(text, "+ "):
			kind, text = screen.BlockItem, text[2:]
		case strings.HasPrefix(text, ">"):
			text = strings.TrimLeft(text, "> ")
		}
		text = plainInline(text)
		if open && kind == screen.BlockText {
			out[len(out)-1].Text += " " + text
			continue
		}
		out = append(out, blocks(kind, text)...)
		open = kind == screen.BlockText && len(out) > 0
	}
	return out
}

func plainInline(text string) string {
	var out strings.Builder
	for i := 0; i < len(text); i++ {
		switch c := text[i]; c {
		case '\\':
			if i+1 < len(text) {
				i++
				out.WriteByte(text[i])
			}
		case '*', '`':
		case '!', '[':
			plain, length := plainLink(text[i:])
			out.WriteString(plain)
			i += length - 1
		default:
			out.WriteByte(c)
		}
	}
	return out.String()
}

// plainLink gives a link, or a picture, at the start of a text as its label
// and its address, and how long it was. Anything else is its first byte.
func plainLink(text string) (plain string, length int) {
	inner, isPicture := strings.CutPrefix(text, "!")
	inner, opens := strings.CutPrefix(inner, "[")
	label, rest, isLink := strings.Cut(inner, "](")
	address, _, closed := strings.Cut(rest, ")")
	if !opens || !isLink || !closed || strings.Contains(label, "[") {
		return text[:1], 1
	}
	length = len(text) - len(rest) + len(address) + 1
	if isPicture || address == label {
		return label, length
	}
	return label + " (" + address + ")", length
}
