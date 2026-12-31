// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// Verifies: USSD-011, SEC-106.
// The host of a message centre may be on a private network and is never this
// machine, its link or a metadata service, however it is written; the API of
// a provider is a public HTTPS service. No refusal repeats what was given.
func TestAddresses_USSD_011(t *testing.T) {
	t.Parallel()
	for host, ok := range map[string]bool{
		"smsc.operator.example": true, "SMSC.Operator.Example.": true, "10.20.30.40": true, "192.168.4.4": true,
		"172.20.0.9": true, "fd12:3456::9": true, "196.188.120.3": true, "smsc": true,
		"127.0.0.1": false, "::1": false, "::ffff:127.0.0.1": false, "localhost": false, "db.localhost": false, "LOCALHOST.": false,
		"0.0.0.0": false, "::": false, "169.254.169.254": false, "::ffff:169.254.169.254": false, "169.254.7.7": false,
		"fd00:ec2::254": false, "fe80::1": false, "fe80::1%eth0": false, "::1%lo": false, "224.0.0.1": false, "ff02::1": false,
		"127.1": false, "2130706433": false, "0x7f000001": false, "0177.0.0.1": false,
		"smsc.example:2775": false, "user@smsc.example": false, "smsc example": false, "-smsc.example": false, "[::1]": false,
	} {
		err := checkHost(host)
		if (err == nil) != ok {
			t.Errorf("the host %s: %v, want accepted = %t", host, err, ok)
		}
		if err != nil && strings.Contains(err.Error(), host) && host != "::" {
			t.Errorf("the refusal of %s repeats it: %v", host, err)
		}
	}
	for address, ok := range map[string]bool{
		"": true, "https://api.africastalking.com": true, "https://api.example.com:8443/v2": true,
		"http://api.example.com": false, "https://10.0.0.4": false, "https://127.0.0.1": false, "https://localhost": false,
		"https://user:word@api.example.com": false, "https://api.example.com?to=x": false, "https://": false, "ftp://api.example.com": false, "%": false,
	} {
		if err := checkBaseURL(address); (err == nil) != ok {
			t.Errorf("the address %s: %v, want accepted = %t", address, err, ok)
		}
	}
}

// Verifies: USSD-011.
// An allowed network is a range of an operator and never every address.
func TestNetworks_USSD_011(t *testing.T) {
	t.Parallel()
	got, err := parseNetworks([]string{"196.188.7.9/16", "10.0.0.0/8", "196.188.0.0/16", "2001:db8::/48", "10.0.0.7/32"})
	if want := "10.0.0.0/8 10.0.0.7/32 196.188.0.0/16 2001:db8::/48"; err != nil || strings.Join(texts(got), " ") != want {
		t.Errorf("the networks are %v, %v, want %s", got, err, want)
	}
	for _, bad := range []string{"0.0.0.0/0", "::/0", "196.188.0.0/0", "::ffff:0:0/96", "196.188.0.1", "196.188.0.0/33", "operator", ""} {
		if _, err := parseNetworks([]string{"10.0.0.0/8", bad}); err == nil {
			t.Errorf("the network %q is accepted", bad)
		} else if code, _ := plxerr.CodeOf(err); code != plxerr.InvalidFormat {
			t.Errorf("the network %q: %v", bad, err)
		}
	}
}

// Verifies: USSD-002, USSD-011.
// A connection is checked by its profile and by the adapter that would run
// it, and a refusal names a field and no value.
func TestCheck_USSD_002(t *testing.T) {
	t.Parallel()
	const canary = "canary-7391"
	networks := []string{"196.188.0.0/16"}
	centre := map[string]string{"host": "10.1.2.3", "port": "2775", "systemId": "plux"}
	with := func(name, value string) map[string]string {
		out := map[string]string{name: value}
		for k, v := range centre {
			if k != name {
				out[k] = v
			}
		}
		return out
	}
	for name, tc := range map[string]struct {
		profile         string
		values, secrets map[string]string
		networks        []string
		want            plxerr.Code
	}{
		"http":                      {"http-generic", nil, map[string]string{"hmacSecret": canary}, networks, 0},
		"http with a certificate":   {"http-generic", map[string]string{"clientCertSubject": "gw"}, nil, networks, 0},
		"http without a network":    {"http-generic", nil, map[string]string{"hmacSecret": canary}, nil, plxerr.GatewayNotAuthenticated},
		"http that trusts anybody":  {"http-generic", nil, map[string]string{"bearerToken": canary}, networks, plxerr.GatewayNotAuthenticated},
		"a field nobody knows":      {"http-generic", map[string]string{canary: "1"}, map[string]string{"hmacSecret": canary}, networks, plxerr.InvalidFormat},
		"a secret among the values": {"http-generic", map[string]string{"hmacSecret": canary}, nil, networks, plxerr.InvalidFormat},
		"a text mode of its own":    {"http-generic", map[string]string{"textMode": canary}, map[string]string{"hmacSecret": canary}, networks, plxerr.InvalidFormat},
		"smpp":                      {"ethio-telecom-smpp", centre, map[string]string{"password": "word"}, nil, 0},
		"smpp without a password":   {"ethio-telecom-smpp", centre, nil, nil, plxerr.InvalidFormat},
		"smpp with a long password": {"ethio-telecom-smpp", centre, map[string]string{"password": canary}, nil, plxerr.InvalidFormat},
		"smpp to this machine":      {"ethio-telecom-smpp", with("host", "127.0.0.1"), map[string]string{"password": "word"}, nil, plxerr.InvalidFormat},
		"smpp with a wrong port":    {"ethio-telecom-smpp", with("port", canary), map[string]string{"password": "word"}, nil, plxerr.InvalidFormat},
		"smpp with a wrong bind":    {"ethio-telecom-smpp", with("bindMode", canary), map[string]string{"password": "word"}, nil, plxerr.InvalidFormat},
		"an own gateway":            {"plux-ussd-gateway", map[string]string{"clientCertSHA256": strings.Repeat("ab", 32), "country": "ET"}, nil, networks, 0},
		"an own gateway with an application": {"plux-ussd-gateway", map[string]string{
			"clientCertSHA256": strings.Repeat("ab", 32), "confirmationPurpose": "bank.pay", "confirmationApplication": "bank",
		}, nil, networks, 0},
		"an own gateway without its certificate": {"plux-ussd-gateway", map[string]string{"country": "ET"}, nil, networks, plxerr.InvalidFormat},
		"an own gateway with a wrong one":        {"plux-ussd-gateway", map[string]string{"clientCertSHA256": canary}, nil, networks, plxerr.GatewayNotAuthenticated},
		"an own gateway without a network":       {"plux-ussd-gateway", map[string]string{"clientCertSHA256": strings.Repeat("ab", 32)}, nil, nil, plxerr.GatewayNotAuthenticated},
		"an own gateway with half a name": {"plux-ussd-gateway", map[string]string{
			"clientCertSHA256": strings.Repeat("ab", 32), "confirmationPurpose": canary,
		}, nil, networks, plxerr.InvalidFormat},
		"the simulator": {"simulator", nil, nil, nil, 0},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p, err := profile.Lookup(tc.profile)
			if err != nil {
				t.Fatal(err)
			}
			allowed, err := parseNetworks(tc.networks)
			if err != nil {
				t.Fatal(err)
			}
			err = check(p, tc.values, tc.secrets, allowed)
			if code, _ := plxerr.CodeOf(err); (err == nil) != (tc.want == 0) || code != tc.want {
				t.Fatalf("got %v, want the code %v", err, tc.want)
			}
			if err != nil && strings.Contains(err.Error(), canary) {
				t.Error("the refusal repeats a value")
			}
		})
	}
}
