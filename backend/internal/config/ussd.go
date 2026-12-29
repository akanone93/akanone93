// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package config

import (
	"maps"
	"net/url"
	"regexp"
	"slices"
)

// regionPattern is the form of an ISO 3166-1 alpha-2 code.
var regionPattern = regexp.MustCompile(`^[A-Z]{2}$`)

var (
	// environmentPattern is the form of an environment's identifier.
	environmentPattern = regexp.MustCompile(`^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$`)
	// fingerprintPattern is a SHA-256 as sha256sum prints it.
	fingerprintPattern = regexp.MustCompile(`^[0-9a-f]{64}$`)
)

// USSD configures the ussd role, which serves USSD sessions to the gateways
// of the operators (USSD-001). It is read only when the process runs the
// role. Short codes, routes and adapters are configured through the API, and
// every size, rate and time budget is a limit of the registry (LIM-001).
type USSD struct {
	// Listen is the address the operators' HTTP gateways call. It is a
	// listener of its own, apart from the API's (DEP-061).
	Listen string `json:"listen"`
	// TLS is what the listener presents and whom it trusts. Without it the
	// listener is plaintext, which a production installation refuses.
	TLS USSDTLS `json:"tls"`
	// InternalTLS is the role's identity towards the api, gateway and
	// fnrunner roles (SEC-043).
	InternalTLS InternalTLS `json:"internalTLS"`
	// APIURL is the base URL of the api role, from which this role fetches
	// releases, control documents and configuration as a device does (L-8).
	APIURL string `json:"apiURL"`
	// GatewayURL is the base URL of the gateway role, through which every
	// call to a customer's API goes (L-8).
	GatewayURL string `json:"gatewayURL"`
	// RuntimeID names the enrolled server runtime this deployment is
	// (USSD-031).
	RuntimeID string `json:"runtimeID"`
	// TrustedRoots pins the update metadata of environments: the environment's
	// identifier to the SHA-256, in hexadecimal, of its first root file, as
	// `sha256sum 1.root.json` prints it. An environment that is not listed is
	// trusted by the first root the api role gives, as long as the process
	// runs (SEC-051).
	TrustedRoots map[string]string `json:"trustedRoots"`
	// RequireTrustedRoots refuses the environments TrustedRoots does not list.
	RequireTrustedRoots bool `json:"requireTrustedRoots"`
	// DatabaseURL connects as the role's own restricted database user
	// (DEP-063); set it with PLUX_USSD_DATABASE_URL. A process that also runs
	// the api role may leave it empty and share that role's connections.
	DatabaseURL Secret `json:"databaseURL"`
	// DataResidencyRegion is the country the installation keeps its data in,
	// as an ISO 3166-1 code; empty declares none (USSD-037). The api role
	// reads it too, to warn about a connection outside it.
	DataResidencyRegion string `json:"dataResidencyRegion"`
	// AllowSimulator permits connections to the simulator in place of an
	// operator. Whoever reaches it can pose as any caller, so a production
	// installation refuses it and every start with it logs a warning. The
	// api role reads it too.
	AllowSimulator bool `json:"allowSimulator"`
	// DrainTimeout bounds how long the role finishes running requests when it
	// stops. server.shutdownGrace bounds the whole process, so a longer value
	// has no effect.
	DrainTimeout Duration `json:"drainTimeout"`
}

// USSDTLS is the identity of the ussd role's listener.
type USSDTLS struct {
	// CertFile and KeyFile are the PEM certificate chain and private key.
	CertFile string `json:"certFile"`
	KeyFile  string `json:"keyFile"`
	// ClientCAFile holds the authorities that sign the gateways' client
	// certificates. A certificate a gateway presents must verify against
	// them; whether a gateway must present one is its adapter's
	// configuration (USSD-011). Without the file no certificate is asked for.
	ClientCAFile string `json:"clientCAFile"`
}

// validateUSSD checks the ussd section when the process runs the role. What
// the role reaches in its own process, because the api or gateway role runs
// beside it, need not be configured.
func (c *Config) validateUSSD(p *problems) {
	if c.USSD.AllowSimulator && c.Server.Production {
		p.addf("ussd.allowSimulator", "a production installation takes callers' numbers only from an authenticated operator (USSD-011); remove it")
	}
	if !c.Has(RoleUSSD) {
		return
	}
	u := c.USSD
	if u.Listen == "" {
		p.addf("ussd.listen", "must be set when the ussd role runs")
	}
	c.validateUSSDTLS(p)
	c.validateUSSDRoutes(p)
	c.validateUSSDDatabase(p)
	c.validateUSSDRoots(p)
	if u.DataResidencyRegion != "" && !regionPattern.MatchString(u.DataResidencyRegion) {
		p.addf("ussd.dataResidencyRegion", "%q is not an ISO 3166-1 code of two capital letters, such as ET", u.DataResidencyRegion)
	}
	p.positive("ussd.drainTimeout", int64(u.DrainTimeout))
}

// validateUSSDTLS checks the identities of the role: the one it shows the
// operators and the one it shows the other roles.
func (c *Config) validateUSSDTLS(p *problems) {
	t := c.USSD.TLS
	switch {
	case (t.CertFile == "") != (t.KeyFile == ""):
		p.addf("ussd.tls", "certFile and keyFile must be set together")
	case t.CertFile == "" && t.ClientCAFile != "":
		p.addf("ussd.tls.clientCAFile", "needs certFile and keyFile: a client certificate is presented over TLS")
	case t.CertFile == "" && c.Server.Production:
		p.addf("ussd.tls", "a production installation serves the operators' gateways over TLS; set certFile and keyFile")
	}
	i := c.USSD.InternalTLS
	complete := i.CAFile != "" && i.CertFile != "" && i.KeyFile != ""
	if !complete && (i.Enabled() || !c.Has(RoleAPI)) {
		p.addf("ussd.internalTLS", "caFile, certFile and keyFile must all be set: the role calls the other roles over mutual TLS (SEC-043)")
	}
}

// validateUSSDRoutes checks the way to the api and the gateway role. The api
// role serves the gateway as well.
func (c *Config) validateUSSDRoutes(p *problems) {
	for _, r := range []struct {
		path, url, use string
		inProcess      bool
	}{
		{"ussd.apiURL", c.USSD.APIURL, "the role fetches releases and configuration from the api role", c.Has(RoleAPI)},
		{"ussd.gatewayURL", c.USSD.GatewayURL, "the role calls customers' APIs only through the gateway role", c.ServesHTTP()},
	} {
		if r.url == "" {
			if !r.inProcess {
				p.addf(r.path, "must be set: %s (L-8)", r.use)
			}
			continue
		}
		if u, err := url.Parse(r.url); err != nil || u.Scheme != "https" || u.Host == "" {
			p.addf(r.path, "%q is not an https:// URL; the roles speak mutual TLS (SEC-043)", r.url)
		}
	}
}

// validateUSSDDatabase checks that the role connects as a user of its own: a
// session of a phone network must not hold the rights of the api role
// (DEP-063).
func (c *Config) validateUSSDDatabase(p *problems) {
	own, main := c.USSD.DatabaseURL, c.Database.URL
	if own == "" {
		if !c.Has(RoleAPI) {
			p.addf("ussd.databaseURL", "must be set (or PLUX_USSD_DATABASE_URL): the role connects as its own restricted database user (DEP-063)")
		}
		return
	}
	checkDatabaseURL(p, "ussd.databaseURL", own)
	if main != "" && databaseUser(own) == databaseUser(main) {
		p.addf("ussd.databaseURL", "must name another user than database.url: the role has a restricted database user of its own, such as plux_ussd (DEP-063)")
	}
}

// validateUSSDRoots checks the pinned roots. No message repeats a value: a
// wrong one may be anything that was pasted there.
func (c *Config) validateUSSDRoots(p *problems) {
	for _, env := range slices.Sorted(maps.Keys(c.USSD.TrustedRoots)) {
		if !environmentPattern.MatchString(env) {
			p.addf("ussd.trustedRoots", "%q is not the identifier of an environment", env)
		}
		if !fingerprintPattern.MatchString(c.USSD.TrustedRoots[env]) {
			p.addf("ussd.trustedRoots", "the value of %q is not a SHA-256 in 64 hexadecimal digits", env)
		}
	}
	if c.USSD.RequireTrustedRoots && len(c.USSD.TrustedRoots) == 0 {
		p.addf("ussd.requireTrustedRoots", "needs ussd.trustedRoots: without a root the role could serve no environment")
	}
}

// databaseUser returns the user a connection string names, or "" for none.
func databaseUser(s Secret) string {
	u, err := url.Parse(s.Value())
	if err != nil {
		return ""
	}
	if user := u.Query().Get("user"); user != "" {
		return user
	}
	return u.User.Username()
}

// ussdWarnings lists the ussd settings that are valid but unsafe.
func (c *Config) ussdWarnings() []string {
	var w []string
	if c.USSD.AllowSimulator {
		w = append(w, "ussd.allowSimulator is set: whoever reaches a simulator connection can pose as any caller; it is for tests and development only")
	}
	if !c.Has(RoleUSSD) {
		return w
	}
	if c.USSD.TLS.CertFile == "" {
		w = append(w, "ussd.tls is not set: the ussd role serves the operators' gateways over plain HTTP, so callers' numbers and PINs travel unencrypted; it is for tests and development only")
	}
	if c.USSD.DatabaseURL == "" {
		w = append(w, "ussd.databaseURL is not set: the ussd role shares the api role's database user instead of the restricted one (DEP-063)")
	}
	if c.Server.Production && !c.USSD.RequireTrustedRoots && len(c.USSD.TrustedRoots) == 0 {
		w = append(w, "ussd.trustedRoots is not set: the ussd role trusts the first update metadata the api role gives it for each environment; pin the roots, or set ussd.requireTrustedRoots (SEC-051)")
	}
	return w
}
