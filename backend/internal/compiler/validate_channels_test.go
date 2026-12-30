// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// TestValidateProjectReportsBlockedElements_CHN_005 checks that the project's
// validation, which Studio's Problems tab reads, keeps the blocked elements a
// page holds: no validation of the page alone sees them.
// Verifies: CHN-005.
func TestValidateProjectReportsBlockedElements_CHN_005(t *testing.T) {
	t.Parallel()
	m := channelProject(t, true, true)
	edit(t, m, expPage, func(d map[string]any) {
		at(t, d, "root/slots/body/children/2")["channels"] = raw(t, `{}`)
		body := at(t, d, "root/slots")["body"].(map[string]any)
		body["children"] = append(body["children"].([]any), raw(t,
			`{"id":"01f0c450-6c00-7000-8000-000000000899","type":"BarcodeScanner"}`))
	})
	v, diags := NewValidator(m, Options{Limits: limits.Defaults(), ValidateOnly: true})
	if v == nil {
		t.Fatalf("diagnostics:\n%s", list(diags))
	}
	got := v.ValidateProject()
	for _, d := range got {
		if d.Code == plxerr.ChannelBlockedElement {
			return
		}
	}
	t.Fatalf("no %s in:\n%s", plxerr.ChannelBlockedElement, list(got))
}
