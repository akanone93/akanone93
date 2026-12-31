// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package screen_test

import (
	"fmt"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// Verifies: SEC-092 — no formatted reply shows what was typed.
func TestRepliesHideWhatWasTyped_SEC_092(t *testing.T) {
	t.Parallel()
	for kind, want := range map[screen.ReplyKind]string{
		0: "none", screen.ReplyChoice: "choice", screen.ReplyText: "text", screen.ReplySecret: "secret",
		screen.ReplyBack: "back", screen.ReplyHome: "home", screen.ReplySkip: "skip", screen.ReplyContinue: "continue",
	} {
		r := screen.Reply{Kind: kind, Text: "4711", Sealed: &screen.Sealed{Envelope: "env-4711", Statement: "st-4711"}}
		for _, verb := range []string{"%v", "%+v", "%#v", "%s"} {
			if got := fmt.Sprintf(verb, r); got != want {
				t.Errorf("%s of %d = %q, want %q", verb, kind, got, want)
			}
			if got := fmt.Sprintf(verb, *r.Sealed); strings.Contains(got, "4711") {
				t.Errorf("%s shows the sealed secret: %q", verb, got)
			}
		}
	}
}
