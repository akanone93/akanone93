// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler_test

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/compiler"
)

// Verifies: AI-040.
func TestHoldsSecret_AI_040(t *testing.T) {
	t.Parallel()
	// The samples are put together here, so that no scanner takes this file
	// for a leak.
	random := "q7Zp2XvR9mKd4TfW8" + "bYc3NsHg6JtLa5E"
	for text, want := range map[string]bool{
		"":                                     false,
		"Build a login page with a password":   false,
		"The api key is stored in Admin":       false,
		"Use https://api.shop.example/orders":  false,
		"0199e000-0000-7000-8000-000000000001": false,
		"use the token " + random + " for it":  true,
		"\"" + random + "\",":                  true,
		"password" + ": " + "winter" + "2026":  true,
		"a password: show/hide":                false,
		"key AKIA" + "QQQQQQQQ" + "QQQQQQQQ":   true,
	} {
		if got := compiler.HoldsSecret(text); got != want {
			t.Errorf("HoldsSecret(%q) = %v, want %v", text, got, want)
		}
	}
}
