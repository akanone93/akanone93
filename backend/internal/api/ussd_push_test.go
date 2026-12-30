// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	ussdpush "github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// A caller that names no use gets the prompt every push was before, and a use
// this version does not know becomes neither of the two.
//
// Verifies: USSD-029.
func TestUssdPushUse_USSD_029(t *testing.T) {
	t.Parallel()
	for use, want := range map[pluxv1.UssdPushUse]ussdpush.Use{
		pluxv1.UssdPushUse_USSD_PUSH_USE_UNSPECIFIED:   ussdpush.UseServerPrompt,
		pluxv1.UssdPushUse_USSD_PUSH_USE_SERVER_PROMPT: ussdpush.UseServerPrompt,
		pluxv1.UssdPushUse_USSD_PUSH_USE_CONFIRMATION:  ussdpush.UseConfirmation,
		99: "99",
	} {
		if got := ussdPushUse(use); got != want {
			t.Errorf("the use %v is %q, want %q", use, got, want)
		}
	}
}
