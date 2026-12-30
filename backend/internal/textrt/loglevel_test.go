// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"log/slog"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// A refused read is expected of a person who has not signed in, and a warning
// of one who has.
func TestARefusedReadBeforeTheSignInIsNoWarning(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		code     plxerr.Code
		signedIn bool
		want     slog.Level
	}{
		{plxerr.DataUnauthorised, false, slog.LevelDebug},
		{plxerr.DataUnauthorised, true, slog.LevelWarn},
		{plxerr.ChannelElementRefused, false, slog.LevelWarn},
	} {
		if got := (&Session{authenticated: c.signedIn}).levelOf(c.code); got != c.want {
			t.Errorf("%s, signed in %t: %s, want %s", c.code, c.signedIn, got, c.want)
		}
	}
}
