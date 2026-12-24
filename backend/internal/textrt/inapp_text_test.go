// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: USSD-028.
// A person whose action waits in the app reads what to do in their language; for
// every other refusal the runtime promises nothing.
func TestNoticeOfAnApprovalInTheApp_USSD_028(t *testing.T) {
	t.Parallel()
	waits := (&plxerr.Error{Code: plxerr.ExceptionFactorsMissing, Message: "SECRET"}).WithDetail("missing", "inapp").WithDetail("approval", "app")
	for name, tc := range map[string]struct {
		locale string
		err    error
		want   string
	}{
		"in English":         {"en", waits, "Approve this in the app, then dial again."},
		"in German":          {"de-AT", waits, "Bestätigen Sie dies in der App und wählen Sie dann erneut."},
		"in Arabic":          {"ar", waits, "وافق على هذا في التطبيق ثم اتصل مرة أخرى."},
		"in Amharic":         {"am-ET", waits, "ይህን በመተግበሪያው ውስጥ ያጽድቁ፣ ከዚያ እንደገና ይደውሉ።"},
		"in another one":     {"fr", waits, "Approve this in the app, then dial again."},
		"nothing waits":      {"en", plxerr.New(plxerr.ExceptionFactorsMissing, "SECRET"), ""},
		"for another reason": {"en", (&plxerr.Error{Code: plxerr.RiskLimitExceeded, Message: "SECRET"}).WithDetail("approval", "app"), ""},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := openHostProject(t)
			h := hostWith(upstream())
			institution(h)
			s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
			s.locale.tag = tc.locale
			h.approve = func(Transaction, string) (Approval, error) { return Approval{}, tc.err }
			x := pay("1.00", "Abebe")
			_, err := x.answer(t, s, x.must(t, s).ask, answer{secret: typedPIN})
			if code, _ := plxerr.CodeOf(err); code == 0 {
				t.Fatalf("the step went on: %v", err)
			}
			got := ""
			if len(s.notices) > 0 {
				got = s.notices[0].Text
			}
			if got != tc.want || len(s.notices) > 1 {
				t.Errorf("the person reads %q, want %q", got, tc.want)
			}
		})
	}
}
