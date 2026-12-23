// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"net/http"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: SEC-030.
// The streaming route answers a failed upstream as Connect answers it for
// GatewayService/Call.
func TestGatewayStatusOfAFailedUpstream(t *testing.T) {
	t.Parallel()
	err := plxerr.New(plxerr.GatewayUpstreamFailed, "upstream echo did not answer in time")
	if got := gatewayStatus(err); got != http.StatusServiceUnavailable {
		t.Errorf("status = %d, want %d", got, http.StatusServiceUnavailable)
	}
}
