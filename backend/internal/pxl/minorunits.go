// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package pxl

import (
	"encoding/json"
	"math/big"
	"regexp"

	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// wholeUnits is a count of minor units in its one form, within int64's
// eighteen safe digits.
var wholeUnits = regexp.MustCompile(`^(0|-?[1-9][0-9]{0,17})$`)

// MoneyFromMinorUnits reads {"currencyCode", "minorUnits"}, a whole count of
// the currency's smallest unit as text or number (DAT-005, ADR-0154). Other
// members are allowed, as in every answer of a server.
func MoneyFromMinorUnits(v any) (Money, bool) {
	obj, _ := v.(map[string]any)
	code, _ := obj["currencyCode"].(string)
	places, known := minorUnits(code)
	var text string
	switch n := obj["minorUnits"].(type) {
	case string:
		text = n
	case json.Number:
		text = n.String()
	}
	if !known || !wholeUnits.MatchString(text) {
		return Money{}, false
	}
	units, ok := new(big.Int).SetString(text, 10)
	if !ok || !units.IsInt64() {
		return Money{}, false
	}
	return Money{Amount: decimal.New(units.Int64(), uint16(places)), Currency: code}, true //nolint:gosec // At most 4 places.
}

// WithMinorUnits gives v with each amount of money as {"currencyCode",
// "minorUnits"}, the count as text. The result is nil when an amount has
// more places than its currency: nothing is rounded.
func WithMinorUnits(v Value) Value {
	switch x := v.(type) {
	case Money:
		places, known := minorUnits(x.Currency)
		a := x.Amount.Reduced()
		if !known || a.Scale() > places {
			return nil
		}
		units := a.Unscaled()
		for range places - a.Scale() {
			units.Mul(units, big.NewInt(10))
		}
		if !wholeUnits.MatchString(units.String()) {
			return nil
		}
		return Map{"currencyCode": x.Currency, "minorUnits": units.String()}
	case List:
		out := make(List, len(x))
		for i, e := range x {
			if out[i] = WithMinorUnits(e); out[i] == nil && e != nil {
				return nil
			}
		}
		return out
	case Map:
		out := make(Map, len(x))
		for k, e := range x {
			if out[k] = WithMinorUnits(e); out[k] == nil && e != nil {
				return nil
			}
		}
		return out
	default:
		return v
	}
}
