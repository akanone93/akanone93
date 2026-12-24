// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package config

import (
	"net"
	"net/netip"
	"net/url"
	"slices"
	"strconv"
	"strings"
)

// AI configures AI generation (AI-001, ADR-0134). Providers, models and
// credentials are not here: an administrator manages them through the API.
type AI struct {
	// Enabled permits AI in this installation. It is off by default, and
	// nothing calls a model before a provider is set up as well.
	Enabled bool `json:"enabled"`
	// EgressAddr is the host:port of the egress role, the ai role's only way
	// to a provider.
	EgressAddr string `json:"egressAddr"`
	// InternalTLS is the ai role's identity towards the egress role
	// (SEC-043). Its certificate carries egress.ai.clientName as a DNS name.
	InternalTLS InternalTLS `json:"internalTLS"`
}

// EgressAI is what the egress role lets the ai role do beyond a function.
type EgressAI struct {
	// ClientName is the DNS name in the client certificate of the ai role.
	ClientName string `json:"clientName"`
	// PrivateHosts are the "host:port" pairs of local models, such as
	// "ollama:11434": only the ai role reaches them, and only they may have a
	// private address. The api and ai roles read the list too, because it
	// decides which provider counts as local (AI-040).
	PrivateHosts []string `json:"privateHosts"`
}

// LocalModel reports whether a provider's base URL points at one of the
// listed local models.
func (e EgressAI) LocalModel(baseURL string) bool {
	u, err := url.Parse(baseURL)
	if err != nil || u.Hostname() == "" {
		return false
	}
	port := u.Port()
	if port == "" {
		port = map[string]string{"http": "80", "https": "443"}[u.Scheme]
	}
	return slices.Contains(e.PrivateHosts, net.JoinHostPort(strings.ToLower(u.Hostname()), port))
}

// validateAI checks the ai section, and the list of local models wherever
// it is set.
func (c *Config) validateAI(p *problems) {
	for i, host := range c.Egress.AI.PrivateHosts {
		path := "egress.ai.privateHosts[" + strconv.Itoa(i) + "]"
		name, port, err := net.SplitHostPort(host)
		number, perr := strconv.Atoi(port)
		if err != nil || perr != nil || name == "" || number < 1 || number > 65535 {
			p.addf(path, `%q is not a host and port such as "ollama:11434"`, host)
			continue
		}
		if _, err := netip.ParseAddr(name); err == nil {
			p.addf(path, "%q is an address: name the host, because the egress role refuses addresses", host)
		}
		if name != strings.ToLower(name) {
			p.addf(path, "%q must be lower-case", host)
		}
	}
	if len(c.Egress.AI.PrivateHosts) > 0 && c.Egress.AI.ClientName == "" {
		p.addf("egress.ai.clientName", "must be set with privateHosts: only the ai role may reach them")
	}
	if !c.Has(RoleAI) {
		return
	}
	if !c.AI.Enabled {
		p.addf("ai.enabled", "must be true when the ai role runs")
	}
	if c.AI.EgressAddr == "" {
		p.addf("ai.egressAddr", "must be set when the ai role runs: it reaches providers through the egress role only")
	}
	if t := c.AI.InternalTLS; t.CAFile == "" || t.CertFile == "" || t.KeyFile == "" {
		p.addf("ai.internalTLS", "caFile, certFile and keyFile must all be set: the egress role requires mutual TLS (SEC-043)")
	}
}

// aiWarnings lists the AI settings that are valid but widen what the
// installation reaches.
func (c *Config) aiWarnings() []string {
	if c.Has(RoleEgress) && len(c.Egress.AI.PrivateHosts) > 0 {
		return []string{"egress.ai.privateHosts is set: the ai role reaches " + strings.Join(c.Egress.AI.PrivateHosts, ", ") +
			" at a private address; list only the local models you run"}
	}
	return nil
}
