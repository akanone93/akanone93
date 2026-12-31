// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textpack/textpacktest"
)

// Verifies: USSD-021, USSD-027.
//
// A release in which the institution's own gateway could not write the page of a
// secret does not compile, in any of the app's languages.
func TestSecretPagesNeedTheirWords_USSD_021(t *testing.T) {
	t.Parallel()
	type words = map[string]map[string]string
	for name, tc := range map[string]struct {
		change func(w words)
		want   string
	}{
		"complete":                 {func(words) {}, ""},
		"no question for the view": {func(w words) { delete(w["en"], "confirm-text.ask.view"); delete(w["de"], "confirm-text.ask.view") }, `"confirm-text.ask.view", which has no key in en`},
		"no question for the act": {func(w words) {
			delete(w["en"], "confirm-text.ask.archive-delete")
			delete(w["de"], "confirm-text.ask.archive-delete")
		}, `"confirm-text.ask.archive-delete"`},
		"no words for a row":          {func(w words) { delete(w["en"], "confirm-text.row.name"); delete(w["de"], "confirm-text.row.name") }, `"confirm-text.row.name"`},
		"nothing in German":           {func(w words) { delete(w["de"], "confirm-text.row.state") }, "in de"},
		"no word for a secret":        {func(w words) { w["de"]["confirm-text.secrets"] = "," }, "names no word in de"},
		"text that only ICU can read": {func(w words) { w["en"]["confirm-text.act.archive-delete"] = "Delete ''all''" }, "MessageFormat"},
		"a page that is too long":     {func(w words) { w["en"]["confirm-text.act.archive-delete"] = strings.Repeat("Delete archive ", 30) }, "cannot be shown"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			w := textpacktest.Words()
			tc.change(w)
			res := compileFS(textpacktest.Project(t, w))
			got := list(res.Diagnostics)
			if tc.want == "" {
				if res.App == nil {
					t.Fatalf("the app does not compile:\n%s", got)
				}
				return
			}
			found := false
			for _, d := range res.Diagnostics {
				found = found || strings.Contains(d.String(), tc.want) && (d.Code == plxerr.ConfirmationInvalid || strings.Contains(d.String(), "error"))
			}
			if res.App != nil || !found {
				t.Errorf("no error says %q:\n%s", tc.want, got)
			}
		})
	}
}
