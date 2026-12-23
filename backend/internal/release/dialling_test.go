// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"reflect"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Verifies: USSD-036.
func TestDialMember_USSD_036(t *testing.T) {
	t.Parallel()
	type row = dbgen.ListAppDialRoutesRow
	cases := []struct {
		name string
		rows []row
		want SignedUssd
	}{
		{
			name: "lowest code wins, shortest then lowest sub-code",
			rows: []row{
				{Code: "1000", Kind: "root"},
				{Code: "847", Kind: "menu"},
				{Code: "847", Kind: "sub", SubCode: "2*1", PluginKey: "loans"},
				{Code: "847", Kind: "sub", SubCode: "9", PluginKey: "loans"},
				{Code: "847", Kind: "sub", SubCode: "3", PluginKey: "loans"},
				{Code: "847", Kind: "sub", SubCode: "4", Route: "airtime/buy"},
				{Code: "1000", Kind: "sub", SubCode: "1", PluginKey: "cards"},
			},
			want: SignedUssd{Dial: "*847#", Pages: []SignedDialPage{
				{Page: "airtime/buy", Dial: "*847*4#"}, {Plugin: "loans", Dial: "*847*3#"},
			}},
		},
		{
			name: "an app reached only by a sub-code",
			rows: []row{{Code: "847", Kind: "sub", SubCode: "5"}},
			want: SignedUssd{Dial: "*847*5#", Pages: []SignedDialPage{}},
		},
		{
			name: "a code that opens only a page of the app",
			rows: []row{{Code: "847", Kind: "sub", SubCode: "2", PluginKey: "loans"}},
			want: SignedUssd{Pages: []SignedDialPage{{Plugin: "loans", Dial: "*847*2#"}}},
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			got, err := dialMember(c.rows)
			if err != nil || !reflect.DeepEqual(*got, c.want) {
				t.Fatalf("dialMember = %+v, %v; want %+v", got, err, c.want)
			}
		})
	}
}

// Verifies: USSD-036.
func TestDialMember_Refused_USSD_036(t *testing.T) {
	t.Parallel()
	for _, code := range []string{"84A", "847#1", "847;1", ""} {
		if _, err := dialMember([]dbgen.ListAppDialRoutesRow{{Code: code, Kind: "root"}}); err == nil {
			t.Errorf("a code of length %d with other characters was accepted", len(code))
		}
	}
}
