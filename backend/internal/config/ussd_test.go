// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package config

import (
	"fmt"
	"slices"
	"strings"
	"testing"
	"time"
)

// The environment of the tests and the SHA-256 of its first root.
const (
	rootEnvironment = "01f0c450-6c00-7000-8000-000000000001"
	rootSum         = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
)

// ussdSource is a valid configuration of a process that runs only the ussd
// role in production. changes replaces lines by their key; an empty value
// removes the line.
func ussdSource(changes map[string]string) string {
	lines := []struct{ key, line string }{
		{"roles", "server:\n  roles: [ussd]"},
		{"production", "  production: true"},
		{"cache", "cache:\n  backend: valkey\n  valkeyURL: \"rediss://valkey:6379\""},
		{"database", ""},
		{"listen", "ussd:\n  listen: \":8447\""},
		{"tls", "  tls: {certFile: /u.crt, keyFile: /u.key, clientCAFile: /gateways.crt}"},
		{"internalTLS", "  internalTLS: {caFile: /ca.crt, certFile: /i.crt, keyFile: /i.key}"},
		{"apiURL", "  apiURL: \"https://api:8443\""},
		{"gatewayURL", "  gatewayURL: \"https://gateway:8443\""},
		{"databaseURL", "  databaseURL: \"postgres://plux_ussd:s3cret@db/plux?sslmode=verify-full\""},
		{"region", "  dataResidencyRegion: \"ET\""},
		{"roots", "  trustedRoots: {\"" + rootEnvironment + "\": \"" + rootSum + "\"}"},
		{"drainTimeout", ""},
	}
	var b strings.Builder
	for _, l := range lines {
		if v, ok := changes[l.key]; ok {
			l.line = v
		}
		if l.line != "" {
			b.WriteString(l.line + "\n")
		}
	}
	return b.String()
}

// Verifies: USSD-001, DEP-063.
// A process with only the ussd role needs no main database, object storage
// or signing key, and says nothing about them.
func TestUSSDRoleRunsAlone_USSD_001(t *testing.T) {
	t.Parallel()
	c := parse(t, ussdSource(nil))
	if !c.Has(RoleUSSD) || !c.NoMainDatabase() || c.NoDataAccess() || c.ServesHTTP() {
		t.Errorf("roles %v: NoMainDatabase %v, NoDataAccess %v, ServesHTTP %v", c.Server.Roles, c.NoMainDatabase(), c.NoDataAccess(), c.ServesHTTP())
	}
	if c.USSD.Listen != ":8447" || c.USSD.DrainTimeout.Duration() != 30*time.Second || c.USSD.DataResidencyRegion != "ET" {
		t.Errorf("section = %+v", c.USSD)
	}
	if w := c.Warnings(); len(w) != 0 {
		t.Errorf("a safe configuration warns: %v", w)
	}
	if s := c.USSD.DatabaseURL; strings.Contains(fmt.Sprintf("%v %+v %s", s, c.USSD, c), "s3cret") {
		t.Error("the password of the database is printed")
	}
}

// Verifies: USSD-001, USSD-037, DEP-063, CHN-012.
func TestUSSDRoleIsValidated_USSD_001(t *testing.T) {
	t.Parallel()
	with := func(key, line string) string { return ussdSource(map[string]string{key: line}) }
	const main = "database:\n  url: \"postgres://plux@db/plux?sslmode=verify-full\""
	mentions(t, []struct{ name, src, want string }{
		{"no listener", with("listen", "ussd:"), "ussd.listen"},
		{"plaintext in production", with("tls", ""), "ussd.tls"},
		{"certificate without key", with("tls", "  tls: {certFile: /u.crt}"), "ussd.tls: certFile and keyFile"},
		{"authorities without certificate", ussdSource(map[string]string{"production": "", "tls": "  tls: {clientCAFile: /ca.crt}"}), "ussd.tls.clientCAFile"},
		{"no internal identity", with("internalTLS", ""), "ussd.internalTLS"},
		{"half an internal identity", with("internalTLS", "  internalTLS: {caFile: /ca.crt}"), "ussd.internalTLS"},
		{"no API", with("apiURL", ""), "ussd.apiURL"},
		{"API without TLS", with("apiURL", "  apiURL: \"http://api:8080\""), "ussd.apiURL"},
		{"no gateway", with("gatewayURL", ""), "ussd.gatewayURL"},
		{"relative gateway", with("gatewayURL", "  gatewayURL: /gateway"), "ussd.gatewayURL"},
		{"no database user", with("databaseURL", ""), "ussd.databaseURL"},
		{"another database", with("databaseURL", "  databaseURL: \"mysql://plux_ussd@db/plux?sslmode=verify-full\""), "ussd.databaseURL"},
		{"database without a verified certificate", with("databaseURL", "  databaseURL: \"postgres://plux_ussd@db/plux?sslmode=require\""), "ussd.databaseURL"},
		{"the api role's database user", ussdSource(map[string]string{"database": main, "databaseURL": "  databaseURL: \"postgres://plux@db2/plux?sslmode=verify-full\""}), "another user than database.url"},
		{"the same user as a parameter", ussdSource(map[string]string{"database": main, "databaseURL": "  databaseURL: \"postgres://db/plux?user=plux&sslmode=verify-full\""}), "another user than database.url"},
		{"a country's name", with("region", "  dataResidencyRegion: Ethiopia"), "ussd.dataResidencyRegion"},
		{"a small letter", with("region", "  dataResidencyRegion: et"), "ussd.dataResidencyRegion"},
		{"the simulator in production", with("region", "  allowSimulator: true"), "ussd.allowSimulator"},
		{"no time to drain", with("drainTimeout", "  drainTimeout: 0s"), "ussd.drainTimeout"},
		{"memory cache alone", ussdSource(map[string]string{"production": "", "cache": ""}), "CHN-012"},
		{"memory cache in production", ussdSource(map[string]string{
			"roles": "server:\n  publicBaseURL: https://plux.example\n  behindTLSProxy: true\n  roles: [api, worker, ussd]", "cache": "", "database": main,
		}), "CHN-012"},
		{"beside a worker without a main database", with("roles", "server:\n  roles: [worker, ussd]"), "database.url: must be set"},
	})
}

// Verifies: USSD-001.
// What the role reaches in its own process need not be configured, and the
// shortcuts of a development machine are allowed but never silent.
func TestUSSDRoleBesideTheAPI_USSD_001(t *testing.T) {
	t.Parallel()
	c := parse(t, withServer("  roles: [api, worker, ussd]\n")+"ussd:\n  listen: \":8447\"\n")
	if c.NoMainDatabase() {
		t.Error("a process with the api role claims to need no main database")
	}
	var tls, database int
	for _, w := range c.Warnings() {
		tls += strings.Count(w, "ussd.tls is not set")
		database += strings.Count(w, "ussd.databaseURL is not set")
	}
	if tls != 1 || database != 1 {
		t.Errorf("warnings = %v", c.Warnings())
	}
	// The gateway role is enough for the calls to customers, but not for
	// releases.
	got := refuse(t, withServer("  roles: [gateway, ussd]\n")+"cache:\n  backend: valkey\n  valkeyURL: \"valkey://v\"\nussd:\n  listen: \":8447\"\n")
	if !strings.Contains(got, "ussd.apiURL") || strings.Contains(got, "ussd.gatewayURL") {
		t.Errorf("beside the gateway role: %s", got)
	}
	// The api role reads whether the simulator is permitted.
	c = parse(t, withServer("")+"ussd:\n  allowSimulator: true\n")
	if !slices.ContainsFunc(c.Warnings(), func(w string) bool { return strings.Contains(w, "ussd.allowSimulator is set") }) {
		t.Errorf("the simulator is permitted without a warning: %v", c.Warnings())
	}
	// Without the role the rest of the section is not read.
	parse(t, withServer("")+"ussd:\n  dataResidencyRegion: nowhere\n")
}

// Verifies: SRV-008.
func TestUSSDDatabaseURLFromTheEnvironment_SRV_008(t *testing.T) {
	t.Parallel()
	c, err := Parse([]byte(ussdSource(map[string]string{"databaseURL": ""})), func(name string) (string, bool) {
		return "postgres://plux_ussd@db/plux?sslmode=verify-full", name == "PLUX_USSD_DATABASE_URL"
	})
	if err != nil || c.USSD.DatabaseURL == "" {
		t.Errorf("Parse: %v", err)
	}
}

// Verifies: USSD-034, SEC-051.
// The roots of environments are pinned by a full SHA-256; a production
// installation that pins none is told so, and one that demands them needs
// some.
func TestUSSDTrustedRoots_USSD_034(t *testing.T) {
	t.Parallel()
	with := func(line string) string { return ussdSource(map[string]string{"roots": line}) }
	c := parse(t, with("  requireTrustedRoots: true\n  trustedRoots: {\""+rootEnvironment+"\": \""+rootSum+"\"}"))
	if !c.USSD.RequireTrustedRoots || c.USSD.TrustedRoots[rootEnvironment] != rootSum || len(c.Warnings()) != 0 {
		t.Errorf("section %+v, warnings %v", c.USSD, c.Warnings())
	}
	c = parse(t, with(""))
	if w := c.Warnings(); len(w) != 1 || !strings.Contains(w[0], "ussd.trustedRoots") {
		t.Errorf("warnings without roots = %v", w)
	}
	c = parse(t, ussdSource(map[string]string{"roots": "", "production": ""}))
	for _, w := range c.Warnings() {
		if strings.Contains(w, "ussd.trustedRoots") {
			t.Errorf("a development installation is warned: %s", w)
		}
	}
	mentions(t, []struct{ name, src, want string }{
		{"a key instead of an identifier", with("  trustedRoots: {production: \"" + rootSum + "\"}"), "not the identifier of an environment"},
		{"a short hash", with("  trustedRoots: {\"" + rootEnvironment + "\": \"e3b0c442\"}"), "64 hexadecimal digits"},
		{"required but not given", with("  requireTrustedRoots: true"), "ussd.requireTrustedRoots"},
	})
}

// Verifies: USSD-032.
func TestRuntimeKeyNames_USSD_032(t *testing.T) {
	t.Parallel()
	c := parse(t, ussdSource(nil))
	if k := c.Signing.Keys; k.RuntimeProof != "plux-runtime-proof" || k.RuntimeAgreement != "plux-runtime-agreement" {
		t.Errorf("defaults = %q, %q", k.RuntimeProof, k.RuntimeAgreement)
	}
	c = parse(t, ussdSource(nil)+"signing:\n  keys: {runtimeProof: proof-et, runtimeAgreement: agree-et}\n")
	if k := c.Signing.Keys; k.RuntimeProof != "proof-et" || k.RuntimeAgreement != "agree-et" {
		t.Errorf("names = %q, %q", k.RuntimeProof, k.RuntimeAgreement)
	}
	keys := func(line string) string { return withServer("") + "signing:\n  keys: {" + line + "}\n" }
	mentions(t, []struct{ name, src, want string }{
		{"one key for both", keys("runtimeProof: one, runtimeAgreement: one"), "must differ from signing.keys.runtimeProof"},
		{"the audit key", keys("runtimeProof: audit"), "must differ from signing.keys.audit"},
		{"not a name", keys("runtimeAgreement: \"Agree/1\""), "signing.keys.runtimeAgreement"},
	})
}
