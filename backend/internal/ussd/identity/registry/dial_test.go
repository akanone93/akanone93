// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"net/netip"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/httpx"
)

// Verifies: SEC-163.
// A delegate reaches private addresses only where it was allowed to, and never
// the services a cloud keeps beside them.
func TestPolicyFor_SEC_163(t *testing.T) {
	t.Parallel()
	for name, tc := range map[string]struct {
		allow   bool
		address string
		want    bool
	}{
		"public":                      {false, "8.8.8.8", true},
		"private, not allowed":        {false, "10.1.2.3", false},
		"loopback, not allowed":       {false, "127.0.0.1", false},
		"private, allowed":            {true, "10.1.2.3", true},
		"loopback, allowed":           {true, "127.0.0.1", true},
		"link-local, allowed":         {true, "169.254.169.254", false},
		"metadata of a cloud":         {true, "fd00:ec2::254", false},
		"metadata of another cloud":   {true, "100.100.100.200", false},
		"public beside private ones":  {true, "8.8.8.8", true},
		"a mapped private address":    {false, "::ffff:10.1.2.3", false},
		"a mapped link-local address": {true, "::ffff:169.254.169.254", false},
	} {
		if err := PolicyFor(httpx.Policy{}, tc.allow).Check(netip.MustParseAddr(tc.address)); (err == nil) != tc.want {
			t.Errorf("%s: %v", name, err)
		}
	}
	vpn := httpx.Policy{Allow: []netip.Prefix{netip.MustParsePrefix("192.0.2.0/24")}}
	if PolicyFor(vpn, true).Check(netip.MustParseAddr("192.0.2.9")) != nil {
		t.Error("the installation's own networks were lost")
	}
}
