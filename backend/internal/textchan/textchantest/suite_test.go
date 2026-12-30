// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchantest_test

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
)

// The suite that judges a channel runs against the test channel in its own
// package too, so that a change of the suite is seen where it is made.
//
// Verifies: CHN-012.
func TestRun_CHN_012(t *testing.T) {
	t.Parallel()
	textchantest.Run(t, textchantest.Setup{
		Channel: testchan.Channel{},
		Budget:  textchan.Budget{Chars: map[string]int{testchan.Encoding: 80}},
		Conversation: []textchantest.Exchange{
			{Want: "2=Transfer"},
			{Sent: "2", Want: "P:Amount"},
			{Sent: "50", Want: "P:PIN"},
			{Sent: "1234", Want: "B:Sent 50"},
		},
	})
}
