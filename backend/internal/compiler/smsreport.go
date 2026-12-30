// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"encoding/json"
	"slices"
	"strings"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/l10n"
	"github.com/nightCode42/plux3/backend/internal/l10n/mf"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// The sizes of a short message (3GPP TS 23.040), in septets of GSM-7 and in
// UTF-16 units of UCS-2: alone, and as a part of a longer one, whose header
// takes some of it.
const (
	smsSingleGSM, smsPartGSM   = 160, 153
	smsSingleUCS2, smsPartUCS2 = 70, 67
)

// The encodings of an SMSText.
const (
	SMSEncodingGSM7 = "GSM-7"
	SMSEncodingUCS2 = "UCS-2"
)

// SMSTemplate describes a declared SMS template for its author (CLI-014).
type SMSTemplate struct {
	Plugin string     `json:"plugin"`
	Key    string     `json:"key"`
	Params []SMSParam `json:"params"`
	// Languages are those the template has a text in; a literal or computed
	// text is in the app's default language only.
	Languages []SMSText `json:"languages"`
	// Missing are the supported languages without a text.
	Missing []string `json:"missing"`
}

// SMSParam is a parameter of a template.
type SMSParam struct {
	Name     string `json:"name"`
	Type     string `json:"type"`
	Required bool   `json:"required"`
}

// SMSText is a template's text in one language, measured with sample
// parameters: the shortest ones (empty strings, zeros) and typical ones.
type SMSText struct {
	Language string `json:"language"`
	// Encoding is that of the typical text; it is empty, like the counts are
	// zero, when the text cannot be computed from sample parameters.
	Encoding string `json:"encoding"`
	Shortest int    `json:"segmentsShortest"`
	Typical  int    `json:"segmentsTypical"`
}

// smsSegments returns how many short messages text takes and its encoding,
// counting as the gateways split: a pair of units stays together.
func smsSegments(text string) (int, string) {
	units, ucs2 := screenLength(text)
	single, part, encoding := smsSingleGSM, smsPartGSM, SMSEncodingGSM7
	if ucs2 {
		single, part, encoding = smsSingleUCS2, smsPartUCS2, SMSEncodingUCS2
	}
	if units <= single {
		return 1, encoding
	}
	n, used := 1, 0
	for _, r := range text {
		width := 1
		switch {
		case ucs2:
			width = utf16.RuneLen(r)
		case strings.ContainsRune(gsmExtension, r):
			width = 2
		}
		if used+width > part {
			n, used = n+1, 0
		}
		used += width
	}
	return n, encoding
}

// measureSMS describes a template; its expressions are already type-checked.
func (u *unit) measureSMS(pl *plugin, tpl schema.SmsTemplate, ptr string) SMSTemplate {
	out := SMSTemplate{Plugin: pl.doc.Key, Key: tpl.Key, Params: []SMSParam{}, Languages: []SMSText{}, Missing: []string{}}
	for _, p := range tpl.Params {
		out.Params = append(out.Params, SMSParam{Name: p.Name, Type: p.Type, Required: p.Required != nil && *p.Required})
	}
	app := u.project.App.Doc
	var ref struct {
		ID   string                     `json:"$t"`
		Args map[string]json.RawMessage `json:"args"`
	}
	if json.Unmarshal(tpl.Text, &ref) != nil || ref.ID == "" {
		render := func(typical bool) (string, bool) {
			s, ok := u.sample(pl, tpl, tpl.Text, ptr+"/text", typical).(string)
			return s, ok
		}
		out.Languages = append(out.Languages, measureText(app.DefaultLocale, render))
		for _, tag := range app.SupportedLocales {
			if tag != app.DefaultLocale {
				out.Missing = append(out.Missing, tag)
			}
		}
		return out
	}
	have := u.messages(ref.ID)
	for _, tag := range app.SupportedLocales {
		if _, ok := have[tag]; !ok {
			out.Missing = append(out.Missing, tag)
		}
	}
	for _, tag := range sortedKeys(have) {
		render := func(typical bool) (string, bool) {
			msg, err := mf.Parse(have[tag])
			loc, lerr := l10n.Load(tag)
			if err != nil || lerr != nil {
				return "", false
			}
			args := map[string]any{}
			for name, raw := range ref.Args {
				args[name] = messageArg(u.sample(pl, tpl, raw, ptr+"/text/args/"+name, typical))
			}
			s, err := msg.Format(loc, args)
			return s, err == nil
		}
		out.Languages = append(out.Languages, measureText(tag, render))
	}
	return out
}

// messages returns the translations of a message, by locale.
func (u *unit) messages(id string) map[string]string {
	out := map[string]string{}
	for _, t := range u.project.Translations {
		if t.Doc == nil {
			continue
		}
		if s, ok := t.Doc.Messages[id]; ok {
			out[t.Doc.Locale] = s
		}
	}
	return out
}

func measureText(tag string, render func(typical bool) (string, bool)) SMSText {
	out := SMSText{Language: tag}
	short, ok := render(false)
	long, okLong := render(true)
	if !ok || !okLong {
		return out
	}
	out.Shortest, _ = smsSegments(short)
	out.Typical, out.Encoding = smsSegments(long)
	return out
}

// sample is the value of a literal or an expression over sample parameters,
// or nil when it cannot be computed.
func (u *unit) sample(pl *plugin, tpl schema.SmsTemplate, raw json.RawMessage, ptr string, typical bool) any {
	var literal any
	if json.Unmarshal(raw, &literal) != nil {
		return nil
	}
	if obj, ok := literal.(map[string]any); !ok || obj["$expr"] == nil {
		return literal
	}
	e := u.exprs[pl.file+"#"+ptr]
	if e == nil || e.prog == nil {
		return nil
	}
	params := pxl.Map{}
	for _, p := range tpl.Params {
		params[p.Name] = sampleParam(p.Type, typical)
	}
	v, err := e.prog.Eval(map[string]pxl.Value{"params": params}, pxl.LimitsFrom(u.opts.Limits))
	if err != nil {
		return nil
	}
	return v
}

// sampleParam is a value of a parameter's type: the shortest one, or a
// typical one. A type without a sample (a record, say) is null.
func sampleParam(typ string, typical bool) pxl.Value {
	base, nullable := strings.CutSuffix(typ, "?")
	if nullable && !typical {
		return nil
	}
	pick := func(short, long pxl.Value) pxl.Value {
		if typical {
			return long
		}
		return short
	}
	switch {
	case base == "string":
		return pick("", "Sample text")
	case base == "int":
		return pick(int64(0), int64(1234))
	case base == "double":
		return pick(float64(0), 1234.5)
	case base == "decimal":
		return pick(decimal.New(0, 0), decimal.New(123450, 2))
	case base == "bool":
		return pick(false, true)
	case base == "money":
		return pick(pxl.Money{Amount: decimal.New(0, 0), Currency: "ETB"},
			pxl.Money{Amount: decimal.New(123450, 2), Currency: "ETB"})
	case base == "date":
		return pxl.Date(0)
	case strings.HasPrefix(base, "list<"):
		return pxl.List{}
	case strings.HasPrefix(base, "map<"):
		return pxl.Map{}
	case slices.Contains([]string{"dateTime", "duration", "color"}, base):
		return nil
	}
	return pick("", "Sample") // an enum
}

// messageArg turns a PXL value into an argument of a message.
func messageArg(v any) any {
	switch x := v.(type) {
	case decimal.Decimal:
		return x.String()
	case pxl.Date:
		return l10n.GregorianDate(2026, 3, 14, 0, 0, 0)
	}
	return v
}
