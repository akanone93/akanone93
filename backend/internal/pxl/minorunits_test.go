// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package pxl

import (
	"bytes"
	"encoding/json"
	"os"
	"reflect"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// Verifies: DAT-005.
// Money in minor units reads and writes as the vectors shared with the Dart
// runtime say, and nothing is rounded.
func TestMinorUnits_DAT_005(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile("../../../schema/testdata/data/minor_units.json")
	if err != nil {
		t.Fatal(err)
	}
	var file struct{ Read, Write [][3]any }
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	if err := dec.Decode(&file); err != nil || len(file.Read) == 0 || len(file.Write) == 0 {
		t.Fatalf("vectors: %v", err)
	}
	for _, v := range file.Read {
		got, ok := MoneyFromMinorUnits(map[string]any{"currencyCode": v[0], "minorUnits": v[1], "note": "x"})
		if want, _ := v[2].(string); ok != (v[2] != nil) || ok && got.Amount.String() != want {
			t.Errorf("read %v = %v, %v", v, got, ok)
		}
	}
	for _, v := range file.Write {
		amount, err := decimal.Parse(v[1].(string))
		if err != nil {
			t.Fatal(err)
		}
		m := Money{Amount: amount, Currency: v[0].(string)}
		got := WithMinorUnits(Map{"list": List{m, nil}})
		var want Value
		if v[2] != nil {
			want = Map{"list": List{Map{"currencyCode": v[0], "minorUnits": v[2]}, nil}}
		}
		if !reflect.DeepEqual(got, want) {
			t.Errorf("write %v = %v, want %v", v, got, want)
		}
	}
	if _, ok := MoneyFromMinorUnits(map[string]any{"amount": "1", "currency": "EUR"}); ok {
		t.Error("the decimal form was read as minor units")
	}
}
