// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"strings"
	"testing"
)

// Verifies: USSD-032.
// A setting or a backend this version does not know is refused, never let
// through.
func TestAllows_Unknown_USSD_032(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		setting, backend string
		want             bool
	}{
		{"any", "file", true},
		{"noFile", "file", false},
		{"noFile", "vault", true},
		{"noFile", "pkcs11", true},
		{"noFile", "kms", false},
		{"pkcs11", "vault", false},
		{"pkcs11", "pkcs11", true},
		{"", "pkcs11", false},
		{"fido", "pkcs11", false},
	} {
		if got := allows(tc.setting, tc.backend); got != tc.want {
			t.Errorf("allows(%q, %q) = %v", tc.setting, tc.backend, got)
		}
	}
}

// Verifies: USSD-031.
// The registry is not built without what it depends on.
func TestNew_Requires_USSD_031(t *testing.T) {
	t.Parallel()
	if _, err := New(Options{}); err == nil {
		t.Error("a registry without a database was built")
	}
}

// Verifies: USSD-031.
// An audit entry spells out a bounded number of scopes and counts the rest.
func TestDescribe_USSD_031(t *testing.T) {
	t.Parallel()
	if got := describe([]Scope{{OrganizationID: "o"}, {OrganizationID: "o", AppID: "a"}}); got != "every app of organisation o, app a" {
		t.Errorf("describe = %q", got)
	}
	if got := describe(make([]Scope, maxAuditedScopes+3)); !strings.HasSuffix(got, ", 3 more") || strings.Count(got, "every app") != maxAuditedScopes {
		t.Errorf("describe = %q", got)
	}
}
