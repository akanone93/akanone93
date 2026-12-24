// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package operators

import (
	"net/netip"
	"testing"
)

// Verifies: USSD-005, SEC-163.
//
// A connection reaches public addresses and those of its own networks that
// are private. No configuration opens this machine, the metadata service or
// more of a private range than it names.
func TestTheNetworksOpenPrivateAddresses_SEC_163(t *testing.T) {
	t.Parallel()
	p := (&Set{}).policy([]netip.Prefix{
		netip.MustParsePrefix("10.20.0.0/16"), netip.MustParsePrefix("169.254.0.0/16"), netip.MustParsePrefix("127.0.0.0/8"),
		netip.MustParsePrefix("192.0.0.0/8"), netip.MustParsePrefix("fd12::/16"),
	})
	for address, want := range map[string]bool{
		"196.188.1.1": true, "10.20.3.4": true, "fd12::1": true,
		"10.21.3.4": false, "169.254.169.254": false, "127.0.0.1": false, "192.168.1.1": false, "fd13::1": false,
	} {
		if got := p.Check(netip.MustParseAddr(address)) == nil; got != want {
			t.Errorf("%s is reached: %t, want %t", address, got, want)
		}
	}
}
