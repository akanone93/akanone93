// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"fmt"
	"strconv"
	"strings"
	"sync"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/pxl/regex"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// judge sets the errors of a form and whether it is valid, as a device does
// after each write (STA-020): a field has the message of the first validator
// it fails, shown once it was touched. An asynchronous validator needs a run
// and is left to the runner.
func (s *Session) judge(e evalEnv, f *formModel, state pxl.Map) pxl.Map {
	values, _ := state[formValues].(pxl.Map)
	touched, _ := state[formTouched].(pxl.Map)
	errs, valid := pxl.Map{}, true
	for _, x := range f.fields {
		errs[x.name] = nil
		message, failed := s.fieldFailure(e, x, values)
		if failed {
			valid = false
			if touched[x.name] == true {
				errs[x.name] = message
			}
		}
	}
	state[formErrors], state[formValid] = errs, valid
	return state
}

// submitErrors is what submitForm and validateForm begin with: every field
// counts as touched, so that all errors show, and the names of the invalid
// fields are returned in the form's order. None means that the form may be
// submitted. Afterwards the view asks the first of them again (USSD-017).
func (s *Session) submitErrors(st *scopeState, f *formModel) []string {
	touched := pxl.Map{}
	for _, x := range f.fields {
		touched[x.name] = true
	}
	st.setForm(f, pxl.Map{formTouched: touched})
	errs := st.formPart(f, formErrors)
	var out []string
	for _, x := range f.fields {
		if errs[x.name] != nil {
			out = append(out, x.name)
		}
	}
	return out
}

// failure is why a value is refused: the key of the runtime's message and
// its arguments.
type failure struct {
	key  string
	args []string
}

func (s *Session) fieldFailure(e evalEnv, x *fieldModel, values pxl.Map) (string, bool) {
	v := values[x.name]
	for _, rule := range x.validators {
		var f *failure
		switch rule.kind {
		case fbs.ValidatorKindAsync:
			continue
		case fbs.ValidatorKindCustom:
			if rule.rule == nil || absent(v) {
				continue
			}
			// The rule sees the value and the form and nothing else.
			ok, err := evalProgram(rule.rule, evalEnv{owner: e.owner}.with("value", v).with("form", values))
			if err != nil || ok != true {
				f = &failure{key: "invalid"}
			}
		default:
			f = s.check(e, rule, v)
		}
		if f != nil {
			return s.failureText(e, rule, *f), true
		}
	}
	return "", false
}

// failureText is the validator's own message, else the runtime's.
func (s *Session) failureText(e evalEnv, rule *validatorModel, f failure) string {
	if rule.translated != nil {
		if text, err := eval(rule.translated, e); err == nil {
			if text, ok := text.(string); ok {
				return text
			}
		}
	}
	if rule.message != "" {
		return rule.message
	}
	return s.deviceText("plux.validation."+f.key, f.args...)
}

func absent(v pxl.Value) bool { return v == nil || v == "" }

// check runs a built-in validator. All but `required` accept an absent
// value, so an optional field is only judged once it is filled in.
func (s *Session) check(e evalEnv, rule *validatorModel, v pxl.Value) *failure {
	if rule.kind == fbs.ValidatorKindRequired {
		text, isText := v.(string)
		list, isList := v.(pxl.List)
		if v == nil || (isText && strings.TrimSpace(text) == "") || (isList && len(list) == 0) {
			return &failure{key: "required"}
		}
		return nil
	}
	if absent(v) {
		return nil
	}
	text, isText := v.(string)
	refuse := func(key string, ok bool) *failure {
		if ok || !isText {
			return nil
		}
		return &failure{key: key}
	}
	switch rule.kind {
	case fbs.ValidatorKindLength:
		return checkLength(rule, v)
	case fbs.ValidatorKindRange:
		return checkRange(rule, v)
	case fbs.ValidatorKindDecimalPrecision:
		return checkPrecision(rule, v)
	case fbs.ValidatorKindDateRange:
		return checkDates(rule, v)
	case fbs.ValidatorKindRegex:
		// A pattern that does not compile refuses every value, not none.
		re, err := regex.Compile(rule.pattern, e.owner.limits.Regex)
		return refuse("pattern", err == nil && re.MatchString(text))
	case fbs.ValidatorKindEmail:
		return refuse("email", pxlCheck("isEmail", text))
	case fbs.ValidatorKindIban:
		return refuse("iban", pxlCheck("isIban", text))
	case fbs.ValidatorKindPhone:
		region := rule.region
		if region == "" {
			region = regionOf(s.locale.tag)
		}
		return refuse("phone", phone.IsValid(text, region))
	default:
		return nil
	}
}

func checkLength(rule *validatorModel, v pxl.Value) *failure {
	var n int64
	switch x := v.(type) {
	case string:
		n = int64(utf8.RuneCountInString(x))
	case pxl.List:
		n = int64(len(x))
	default:
		return nil
	}
	if least, ok := rule.min.value().(int64); ok && n < least {
		return &failure{key: "tooShort", args: []string{"min", strconv.FormatInt(least, 10)}}
	}
	if most, ok := rule.max.value().(int64); ok && n > most {
		return &failure{key: "tooLong", args: []string{"max", strconv.FormatInt(most, 10)}}
	}
	return nil
}

func checkRange(rule *validatorModel, v pxl.Value) *failure {
	d, ok := decimalOf(v)
	if !ok {
		return &failure{key: "notANumber"}
	}
	if least, ok := decimalOf(rule.min.value()); ok && d.Cmp(least) < 0 {
		return &failure{key: "belowMin", args: []string{"min", least.String()}}
	}
	if most, ok := decimalOf(rule.max.value()); ok && d.Cmp(most) > 0 {
		return &failure{key: "aboveMax", args: []string{"max", most.String()}}
	}
	return nil
}

func checkPrecision(rule *validatorModel, v pxl.Value) *failure {
	d, ok := decimalOf(v)
	if !ok {
		return &failure{key: "notANumber"}
	}
	d = d.Reduced()
	scale := max(0, d.Scale())
	if rule.maxScale >= 0 && scale > rule.maxScale {
		return &failure{key: "tooManyDecimals", args: []string{"max", strconv.Itoa(rule.maxScale)}}
	}
	digits := len(d.Abs().Unscaled().String()) - scale
	if rule.maxIntDigits >= 0 && digits > rule.maxIntDigits {
		return &failure{key: "tooManyDigits", args: []string{"max", strconv.Itoa(rule.maxIntDigits)}}
	}
	return nil
}

func checkDates(rule *validatorModel, v pxl.Value) *failure {
	order := func(limit pxl.Value) (int, bool) {
		switch x := v.(type) {
		case pxl.Date:
			y, ok := limit.(pxl.Date)
			return int(x - y), ok
		case pxl.DateTime:
			y, ok := limit.(pxl.DateTime)
			return int(x.Millis - y.Millis), ok
		default:
			return 0, false
		}
	}
	if least := rule.min.value(); least != nil {
		if d, ok := order(least); ok && d < 0 {
			return &failure{key: "belowMin", args: []string{"min", fmt.Sprint(pxl.ToJSON(nil, least))}}
		}
	}
	if most := rule.max.value(); most != nil {
		if d, ok := order(most); ok && d > 0 {
			return &failure{key: "aboveMax", args: []string{"max", fmt.Sprint(pxl.ToJSON(nil, most))}}
		}
	}
	return nil
}

// decimalOf reads a number, or a text that is one, exactly.
func decimalOf(v pxl.Value) (decimal.Decimal, bool) {
	switch x := v.(type) {
	case decimal.Decimal:
		return x, true
	case int64:
		return decimal.FromInt64(x), true
	case float64:
		d, err := decimal.FromFloat64(x)
		return d, err == nil
	case string:
		d, err := decimal.Parse(strings.TrimSpace(x))
		return d, err == nil
	default:
		return decimal.Decimal{}, false
	}
}

// pxlPredicates are the text checks of the PXL library that a form and an
// input share with bindings, so that the three never disagree. They are
// compiled once and never change.
var pxlPredicates = sync.OnceValue(func() map[string]*pxl.Program {
	out := map[string]*pxl.Program{}
	env, err := pxl.NewEnv(pxl.EnvSpec{Roots: map[string]string{"value": "string"}})
	if err != nil {
		return out
	}
	for _, name := range []string{"isEmail", "isIban"} {
		out[name], _, _ = pxl.Compile(name+"(value)", env, pxl.DefaultOptions(), plxerr.Location{})
	}
	return out
})

func pxlCheck(name, text string) bool {
	p := pxlPredicates()[name]
	if p == nil {
		return false
	}
	v, err := p.Eval(map[string]pxl.Value{"value": text}, pxl.LimitsFrom(limits.Defaults()))
	return err == nil && v == true
}

// regionOf is the region of a language tag, such as ET of am-ET.
func regionOf(tag string) string {
	for _, part := range strings.Split(tag, "-")[1:] {
		if len(part) == 2 && part == strings.ToUpper(part) {
			return part
		}
	}
	return ""
}
