// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"errors"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// The detail of PLX-6305 with which a host says that an action waits for the
// person in the registered app (USSD-028).
const (
	detailApproval = "approval"
	approvalInApp  = "app"
)

// inAppNotices tell the person what to do then, by language. An action is run by
// a later session, so this is all the one that ends here can say.
var inAppNotices = map[string]string{
	"en": "Approve this in the app, then dial again.",
	"de": "Bestätigen Sie dies in der App und wählen Sie dann erneut.",
	"ar": "وافق على هذا في التطبيق ثم اتصل مرة أخرى.",
	"am": "ይህን በመተግበሪያው ውስጥ ያጽድቁ፣ ከዚያ እንደገና ይደውሉ።",
}

// noticeInApp adds the notice to the next screen when err says that the action
// waits in the app.
func (s *Session) noticeInApp(err error) {
	var e *plxerr.Error
	if !errors.As(err, &e) || e.Code != plxerr.ExceptionFactorsMissing || e.Details[detailApproval] != approvalInApp {
		return
	}
	language, _, _ := strings.Cut(s.locale.tag, "-")
	text, ok := inAppNotices[language]
	if !ok {
		text = inAppNotices["en"]
	}
	s.addNotice(text, false)
}
