// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd_test

import (
	"context"
	"os/exec"
	"strings"
	"testing"
)

// Verifies: USSD-001, CHN-028.
// The packages of the role hold no signing key and reach no customer API,
// release or document of their own (L-8), and the text runtime knows neither
// the channel nor a database nor a network (CHN-028): none of those packages
// is among their dependencies, however indirect.
func TestLayering_USSD_001(t *testing.T) {
	t.Parallel()
	goTool, err := exec.LookPath("go")
	if err != nil {
		t.Skip("the go tool is not on PATH")
	}
	const module = "github.com/nightCode42/plux3/backend/internal/"
	// The control plane of short codes shares a package with the resolver of
	// the data plane and appends to the audit log, whose package signs
	// checkpoints. So signing is allowed there, and where a runtime uses its
	// own keys, and nowhere else.
	role := []string{module + "pkcs11", module + "gateway", module + "release", module + "document", module + "api"}
	text := append([]string{module + "signing", module + "storage", module + "ussd", "github.com/jackc/pgx"}, role...)
	for _, tc := range []struct {
		name      string
		packages  []string
		forbidden []string
		least     int
	}{
		{"the role and its adapters", []string{module + "ussd", module + "ussd/adapter/..."}, append([]string{module + "signing"}, role...), 50},
		{"the short codes", []string{module + "ussd/routing"}, role, 50},
		// The runtime's own keys come from signing, whose RuntimeKeys cannot
		// sign for a customer.
		{"the sync of a server runtime", []string{module + "ussd/release"}, role, 50},
		{"the calls of a server runtime", []string{module + "ussd/upstream"}, role, 50},
		{"the text runtime", []string{module + "textrt/..."}, append([]string{"net/http"}, text...), 10},
		// Its metrics bring net/http along; the engine itself opens nothing.
		{"the session engine", []string{module + "textchan/..."}, text, 10},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			out, err := exec.CommandContext(context.Background(), goTool, append([]string{"list", "-deps"}, tc.packages...)...).Output() //nolint:gosec // the go tool found on PATH, fixed arguments
			if err != nil {
				t.Fatalf("go list -deps: %v", err)
			}
			deps := strings.Fields(string(out))
			if len(deps) < tc.least {
				t.Fatalf("go list returned %d packages; the check would prove nothing", len(deps))
			}
			for _, dep := range deps {
				for _, bad := range tc.forbidden {
					if dep == bad || strings.HasPrefix(dep, bad+"/") {
						t.Errorf("%s depends on %s", tc.name, dep)
					}
				}
			}
		})
	}
}
