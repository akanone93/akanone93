// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"errors"
	"net"
	"net/netip"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/securelink"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
)

// The kinds of a profile this package treats differently.
const (
	kindHTTP           = "http"
	kindAfricasTalking = "africastalking"
	kindSMPP           = "smpp"
	kindSimulator      = "simulator"
	kindSecureLink     = "securelink"
)

// The fields this package knows by name.
const (
	// fieldPathSecret is the last part of the callback's address, for an
	// adapter that compares it itself. It is drawn here like every other one,
	// so nobody fills it in.
	fieldPathSecret = "pathSecret"
	fieldHost       = "host"
	fieldBaseURL    = "baseUrl"
)

// Bounds on what a person writes; they keep a list readable and are not
// capacity limits. A field can hold a chain of PEM certificates.
const (
	maxName   = 64
	maxValue  = 16 << 10
	maxReason = 500
)

var (
	regionForm = regexp.MustCompile(`^[A-Z]{2}$`)
	// hostForm is a DNS name whose last label starts with a letter. That
	// leaves out the short, octal and hexadecimal forms of an IPv4 address,
	// such as 127.1 and 0x7f000001, which a resolver would accept.
	hostForm = regexp.MustCompile(`^([a-z0-9_]([a-z0-9_-]{0,61}[a-z0-9_])?\.)*[a-z]([a-z0-9-]{0,61}[a-z0-9])?$`)
	// metadataV6 is a cloud's metadata service on a private address.
	metadataV6 = netip.MustParseAddr("fd00:ec2::254")
)

// called reports whether the operator calls a connection of the kind over
// HTTP. Such a connection has an address with a secret part, and networks.
func called(kind string) bool {
	return kind == kindHTTP || kind == kindAfricasTalking || kind == kindSecureLink
}

// profileOf finds a profile by its ID.
func (s *Service) profileOf(id string) (profile.Profile, error) {
	for _, p := range s.profiles {
		if p.ID == id {
			return p, nil
		}
	}
	return profile.Profile{}, plxerr.New(plxerr.InvalidFormat, "there is no gateway profile with this name")
}

// hasPathSecret reports whether the profile's adapter wants the secret part
// of its address as a field.
func hasPathSecret(p profile.Profile) bool {
	return slices.ContainsFunc(p.Fields, func(f profile.Field) bool { return f.Name == fieldPathSecret })
}

// checkName bounds the name of a connection.
func checkName(name string) error {
	if name == "" || !utf8.ValidString(name) || utf8.RuneCountInString(name) > maxName || strings.IndexFunc(name, unicode.IsControl) >= 0 {
		return plxerr.New(plxerr.InvalidFormat, "a name is 1 to %d characters without control characters", maxName)
	}
	return nil
}

// checkRegion checks the form of a declared region; none is allowed.
func checkRegion(region string) error {
	if region != "" && !regionForm.MatchString(region) {
		return plxerr.New(plxerr.InvalidFormat, "the region is an ISO 3166-1 code of two capital letters")
	}
	return nil
}

// checkText refuses a field the database could not store or a list not
// show. The error names the field and never its value.
func checkText(fields map[string]string) error {
	for name, v := range fields {
		if !utf8.ValidString(name) || len(name) > maxName {
			return plxerr.New(plxerr.InvalidFormat, "a field name is not valid")
		}
		if len(v) > maxValue || !utf8.ValidString(v) || strings.ContainsRune(v, 0) {
			return plxerr.New(plxerr.InvalidFormat, "a field is UTF-8 text of at most %d bytes", maxValue)
		}
	}
	return nil
}

// parseNetworks reads the ranges a gateway calls from, sorted and without
// repeats. The whole internet is not a range of an operator, and an
// IPv4 range in IPv6 form would never match a caller.
func parseNetworks(in []string) ([]netip.Prefix, error) {
	out := make([]netip.Prefix, 0, len(in))
	for _, s := range in {
		n, err := netip.ParsePrefix(s)
		if err != nil {
			return nil, plxerr.New(plxerr.InvalidFormat, "an allowed network is not a CIDR range such as 192.0.2.0/24")
		}
		if n.Bits() == 0 || n.Addr().Is4In6() {
			return nil, plxerr.New(plxerr.InvalidFormat, "an allowed network must name the operator's addresses, not every address")
		}
		out = append(out, n.Masked())
	}
	slices.SortFunc(out, func(a, b netip.Prefix) int {
		if c := a.Addr().Compare(b.Addr()); c != 0 {
			return c
		}
		return a.Bits() - b.Bits()
	})
	return slices.Compact(out), nil
}

// check refuses a connection that could not work or would not be safe. In
// secrets, a stored secret is represented by a stand-in, because checking a
// connection is no reason to open one. No value appears in an error.
func check(p profile.Profile, values, secrets map[string]string, networks []netip.Prefix) error {
	if err := profile.Validate(p, values, secrets); err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	if c := p.CountryOf(values); c != "" && !regionForm.MatchString(c) {
		return plxerr.New(plxerr.InvalidFormat, "the country is an ISO 3166-1 code of two capital letters")
	}
	cfg := adapter.Config{Values: values, Secrets: secrets, Networks: networks}
	switch p.Kind {
	case kindHTTP, kindAfricasTalking:
		if len(networks) == 0 {
			return plxerr.New(plxerr.GatewayNotAuthenticated, "the connection needs at least one allowed network the operator calls from")
		}
		if err := checkBaseURL(p.Value(values, fieldBaseURL)); err != nil {
			return err
		}
		// The adapter itself knows whether its callers would be authenticated.
		_, err := httpgw.New(cfg, httpgw.Options{Profile: p, Limits: limits.Defaults(), PathSecret: secrets[fieldPathSecret]})
		return err //nolint:wrapcheck // a domain error
	case kindSecureLink:
		if (values[securelink.PurposeValue] == "") != (values[securelink.ApplicationValue] == "") {
			return plxerr.New(plxerr.InvalidFormat, "the purpose and the application of a confirmation are given together")
		}
		_, err := securelink.New(cfg)
		return err //nolint:wrapcheck // a domain error
	case kindSMPP:
		if err := checkHost(p.Value(values, fieldHost)); err != nil {
			return err
		}
		params, err := smpp.ParamsFromProfile(p, values, secrets)
		if err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		params.Dial = noDial
		_, err = smpp.New(cfg, params, limits.Defaults())
		return err //nolint:wrapcheck // a domain error
	}
	return nil
}

// noDial stands in for the way to an operator while settings are checked;
// nothing connects then.
func noDial(context.Context, string, string) (net.Conn, error) {
	return nil, errors.New("connections: a check opens no connection")
}

// checkHost refuses the address of a message centre that is this machine or
// a service of its network. An operator is reached over a VPN, so a private
// address is allowed. A name is checked again by the dialler when it
// resolves (SEC-163).
func checkHost(host string) error {
	private := httpx.PrivateNetworksPolicy()
	private.AllowLoopback = false
	return checkAddress(fieldHost, host, private)
}

// checkBaseURL refuses a provider's API that is not a public HTTPS service:
// the API key is sent there. A profile without the field has none.
func checkBaseURL(raw string) error {
	if raw == "" {
		return nil
	}
	return CheckEndpoint(fieldBaseURL, raw, httpx.Policy{})
}

// CheckEndpoint refuses the address of an outside service that is not an
// HTTPS one within policy; the zero policy asks for a public address. A name
// is checked again by the dialler when it resolves (SEC-163). The error names
// the field and never its value.
func CheckEndpoint(field, raw string, policy httpx.Policy) error {
	u, err := url.Parse(raw)
	if err != nil || u.Scheme != "https" || u.Host == "" || u.User != nil || u.RawQuery != "" || u.Fragment != "" {
		return plxerr.New(plxerr.InvalidFormat, "the field %s is not an https address", field)
	}
	return checkAddress(field, u.Hostname(), policy)
}

// checkAddress checks the host in a field against a policy.
func checkAddress(field, host string, policy httpx.Policy) error {
	if addr, err := netip.ParseAddr(host); err == nil {
		// A prefix contains no address with a zone, so the policy would let
		// fe80::1%eth0 through.
		if addr.Zone() != "" || addr == metadataV6 || policy.Check(addr) != nil {
			return plxerr.New(plxerr.InvalidFormat, "the field %s names an address a connection may not reach", field)
		}
		return nil
	}
	name := strings.ToLower(strings.TrimSuffix(host, "."))
	if len(name) > 253 || !hostForm.MatchString(name) {
		return plxerr.New(plxerr.InvalidFormat, "the field %s is neither a host name nor an address", field)
	}
	if name == "localhost" || strings.HasSuffix(name, ".localhost") {
		return plxerr.New(plxerr.InvalidFormat, "the field %s names an address a connection may not reach", field)
	}
	return nil
}
