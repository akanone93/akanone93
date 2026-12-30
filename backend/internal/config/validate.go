// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package config

import (
	"crypto/sha256"
	"crypto/x509"
	"encoding/hex"
	"errors"
	"fmt"
	"maps"
	"net/netip"
	"net/url"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/attest/keyattest"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
)

// problems collects validation failures so that one run reports every
// problem, in the order the sections appear (SRV-008).
type problems struct{ errs []error }

// addf records a problem at a configuration path.
func (p *problems) addf(path, format string, args ...any) {
	p.errs = append(p.errs, fmt.Errorf("%s: %s", path, fmt.Sprintf(format, args...)))
}

// oneOf records a problem unless v is one of the allowed values.
func (p *problems) oneOf(path, v string, allowed ...string) bool {
	if slices.Contains(allowed, v) {
		return true
	}
	p.addf(path, "%q is not one of %s", v, strings.Join(allowed, ", "))
	return false
}

// positive records a problem unless v is greater than zero.
func (p *problems) positive(path string, v int64) {
	if v <= 0 {
		p.addf(path, "must be greater than zero")
	}
}

// Validate checks every section and returns every problem it finds. It
// makes no network calls, so it runs offline in
// `plux-server config validate` (SRV-008).
func (c *Config) Validate() error {
	var p problems
	c.validateServer(&p)
	c.validateTransport(&p)
	c.validateDatabase(&p)
	c.validateObjectStorage(&p)
	c.validateCache(&p)
	c.validateSigning(&p)
	c.validateAuth(&p)
	c.validateObservability(&p)
	c.validateTelemetry(&p)
	c.validateLimits(&p)
	c.validateRetention(&p)
	p.positive("audit.checkpointInterval", int64(c.Audit.CheckpointInterval))
	c.validateAssets(&p)
	c.validateAttestation(&p)
	c.validateUpdateMetadata(&p)
	c.validateGateway(&p)
	c.validateEgress(&p)
	c.validateAI(&p)
	c.validateFnRunner(&p)
	c.validateFunctions(&p)
	c.validateBuilder(&p)
	c.validateUSSD(&p)
	c.validateRenderWorker(&p)
	c.validateLicense(&p)
	c.validateNotifications(&p)
	c.validateFederation(&p)
	c.validateDevSession(&p)
	return errors.Join(p.errs...)
}

// validateDevSession checks the dev-session section: the relay's timers are
// positive and it pings more often than it gives up on a silent socket.
func (c *Config) validateDevSession(p *problems) {
	d := c.DevSession
	p.positive("devSession.idleTimeout", int64(d.IdleTimeout))
	p.positive("devSession.pingInterval", int64(d.PingInterval))
	if d.PingInterval >= d.IdleTimeout {
		p.addf("devSession.pingInterval", "must be shorter than devSession.idleTimeout")
	}
	for i, key := range d.EnabledEnvironments {
		if key == "" {
			p.addf(fmt.Sprintf("devSession.enabledEnvironments[%d]", i), "must not be empty")
		}
	}
}

// validateLicense checks the licence file's path. Whether the file exists
// and verifies is decided when the server starts and every hour after, never
// here: validation makes no file access and an absent licence is a normal
// state (GOV-030).
func (c *Config) validateLicense(p *problems) {
	f := c.License.File
	switch {
	case f == "":
	case strings.ContainsRune(f, 0):
		p.addf("license.file", "must not contain a NUL byte")
	case !filepath.IsAbs(f):
		p.addf("license.file", "must be an absolute path, got %q", f)
	}
}

func (c *Config) validateServer(p *problems) {
	if len(c.Server.Roles) == 0 {
		p.addf("server.roles", "must name at least one of api, worker, gateway, ai, egress, builder, fnrunner, ussd")
	}
	seen := map[Role]bool{}
	for i, r := range c.Server.Roles {
		path := "server.roles[" + strconv.Itoa(i) + "]"
		switch r {
		case RoleAPI, RoleWorker, RoleGateway, RoleEgress, RoleFnRunner, RoleBuilder, RoleUSSD, RoleAI:
		default:
			p.addf(path, "%q is not one of api, worker, gateway, ai, egress, fnrunner, builder, ussd", r)
		}
		if seen[r] {
			p.addf(path, "%q is listed twice", r)
		}
		seen[r] = true
	}
	if c.ServesHTTP() {
		if c.Server.Listen == "" {
			p.addf("server.listen", "must be set when the api or gateway role runs")
		}
		if c.Server.PublicBaseURL == "" {
			p.addf("server.publicBaseURL", "must be set when the api or gateway role runs, so that the server can build the links it hands out")
		} else {
			checkURL(p, "server.publicBaseURL", c.Server.PublicBaseURL)
		}
		c.validateStudioBaseURL(p)
	}
	p.positive("server.shutdownGrace", int64(c.Server.ShutdownGrace))
	for i, cidr := range c.Server.TrustedProxies {
		if _, err := netip.ParsePrefix(cidr); err != nil {
			p.addf("server.trustedProxies["+strconv.Itoa(i)+"]", "%q is not a CIDR prefix such as 10.0.0.0/8", cidr)
		}
	}
}

func (c *Config) validateDatabase(p *problems) {
	if c.NoDataAccess() {
		return // fnrunner and egress hold no database credential (ADR-0064)
	}
	if c.Database.URL != "" {
		checkDatabaseURL(p, "database.url", c.Database.URL)
	} else if !c.NoMainDatabase() {
		p.addf("database.url", "must be set (or PLUX_DATABASE_URL)")
	}
	if c.Database.MaxConnections < 1 {
		p.addf("database.maxConnections", "must be at least 1")
	}
}

// checkDatabaseURL records a problem unless a connection string is a
// PostgreSQL URL. It never quotes the string, which carries a password.
func checkDatabaseURL(p *problems, path string, s Secret) {
	if u, err := url.Parse(s.Value()); err != nil {
		p.addf(path, "is not a URL")
	} else if u.Scheme != "postgres" && u.Scheme != "postgresql" {
		p.addf(path, "must be a postgres:// URL")
	}
}

func (c *Config) validateObjectStorage(p *problems) {
	if !p.oneOf("objectStorage.backend", c.ObjectStorage.Backend, "s3", "filesystem") {
		return
	}
	switch c.ObjectStorage.Backend {
	case "s3":
		if c.ObjectStorage.Bucket == "" {
			p.addf("objectStorage.bucket", "must be set for the s3 backend")
		}
		if c.ObjectStorage.Endpoint == "" && c.ObjectStorage.Region == "" {
			p.addf("objectStorage.endpoint", "set an endpoint or a region for the s3 backend")
		}
		if c.ObjectStorage.Endpoint != "" {
			checkURL(p, "objectStorage.endpoint", c.ObjectStorage.Endpoint)
		}
		if (c.ObjectStorage.AccessKeyID == "") != (c.ObjectStorage.SecretAccessKey == "") {
			p.addf("objectStorage.accessKeyID", "set both the access key and the secret, or neither to use an ambient credential")
		}
	case "filesystem":
		if c.ObjectStorage.Directory == "" {
			p.addf("objectStorage.directory", "must be set for the filesystem backend")
		}
	}
	if c.ObjectStorage.CDNBaseURL != "" {
		checkURL(p, "objectStorage.cdnBaseURL", c.ObjectStorage.CDNBaseURL)
	}
	p.positive("objectStorage.signedURLTTL", int64(c.ObjectStorage.SignedURLTTL))
}

func (c *Config) validateCache(p *problems) {
	if !p.oneOf("cache.backend", c.Cache.Backend, "memory", "valkey") {
		return
	}
	if c.Cache.Backend == "valkey" && c.Cache.ValkeyURL == "" {
		p.addf("cache.valkeyURL", "must be set for the valkey backend (or PLUX_CACHE_VALKEY_URL)")
	}
	if c.Cache.Backend == "memory" && c.Has(RoleUSSD) && (c.Server.Production || !c.Has(RoleAPI)) {
		p.addf("cache.backend", "the ussd role keeps live sessions in valkey and refuses to serve them without it (CHN-012); the memory backend is only for development beside the api role")
		return
	}
	if c.Cache.Backend == "memory" && (c.NoDataAccess() || c.Has(RoleAPI) && c.Has(RoleWorker)) {
		return // single-node: the in-memory cache is correct
	}
	if c.Cache.Backend == "memory" {
		p.addf("cache.backend", "the memory backend is single-node only; several replicas need valkey")
	}
}

func (c *Config) validateSigning(p *problems) {
	if !p.oneOf("signing.backend", c.Signing.Backend,
		"file", "pkcs11", "awskms", "gcpkms", "azurekv", "vault") {
		return
	}
	switch c.Signing.Backend {
	case "file":
		if c.Signing.Directory == "" {
			p.addf("signing.directory", "must be set for the file backend")
		}
	case "vault":
		v := c.Signing.Vault
		if v.Address == "" {
			p.addf("signing.vault.address", "must be set for the vault backend")
		} else {
			checkURL(p, "signing.vault.address", v.Address)
		}
		if v.Token == "" {
			p.addf("signing.vault.token", "must be set for the vault backend; use PLUX_SIGNING_VAULT_TOKEN")
		}
		if v.WrapKey != "" && !keyPattern.MatchString(v.WrapKey) {
			p.addf("signing.vault.wrapKey", "must be lower-case letters, digits and hyphens")
		}
	case "pkcs11":
		c.validatePKCS11(p)
	default:
		p.addf("signing.backend", "%q arrives in P6; P2 supports vault and the file backend, which is refused for production environments", c.Signing.Backend)
	}
	// The prefix leaves room for "-" and a 36-character identifier within
	// the 64 characters a key reference may have.
	prefixes := map[string]string{
		"signing.keys.targets": c.Signing.Keys.Targets, "signing.keys.snapshot": c.Signing.Keys.Snapshot,
		"signing.keys.timestamp": c.Signing.Keys.Timestamp, "signing.keys.control": c.Signing.Keys.Control,
	}
	seen := map[string]string{}
	for _, path := range slices.Sorted(maps.Keys(prefixes)) {
		prefix := prefixes[path]
		if !keyPattern.MatchString(prefix) || len(prefix) > 27 {
			p.addf(path, "must be a prefix of at most 27 lower-case letters, digits and hyphens")
			continue
		}
		// One key must never serve two roles: a compromise of an online
		// role would then reach the others (SEC-050).
		if other, ok := seen[prefix]; ok {
			p.addf(path, "must differ from %s", other)
		}
		seen[prefix] = path
	}
}

// validateUpdateMetadata checks the thresholds and expiries of the update
// metadata (SEC-050).
func (c *Config) validateUpdateMetadata(p *problems) {
	u := c.UpdateMetadata
	if u.RootThreshold < 1 {
		p.addf("updateMetadata.rootThreshold", "must be at least 1")
	}
	for _, e := range []struct {
		path string
		d    Duration
	}{
		{"updateMetadata.expiry.timestamp", u.Expiry.Timestamp},
		{"updateMetadata.expiry.snapshot", u.Expiry.Snapshot},
		{"updateMetadata.expiry.targets", u.Expiry.Targets},
		{"updateMetadata.expiry.root", u.Expiry.Root},
	} {
		if e.d.Duration() < time.Hour {
			p.addf(e.path, "must be at least one hour")
		}
	}
	if !keyPattern.MatchString(c.Signing.Keys.Audit) {
		p.addf("signing.keys.audit", "must be lower-case letters, digits and hyphens")
	}
	if !keyPattern.MatchString(c.Signing.Keys.FunctionArtifact) {
		p.addf("signing.keys.functionArtifact", "must be lower-case letters, digits and hyphens")
	}
	c.validateRuntimeKeys(p)
}

// validateRuntimeKeys checks the names of a server runtime's keys: two keys,
// and neither is another key of the installation (USSD-032).
func (c *Config) validateRuntimeKeys(p *problems) {
	k := c.Signing.Keys
	taken := map[string]string{k.Audit: "signing.keys.audit", k.FunctionArtifact: "signing.keys.functionArtifact"}
	for _, r := range []struct{ path, name string }{
		{"signing.keys.runtimeProof", k.RuntimeProof},
		{"signing.keys.runtimeAgreement", k.RuntimeAgreement},
	} {
		if !keyPattern.MatchString(r.name) {
			p.addf(r.path, "must be lower-case letters, digits and hyphens")
			continue
		}
		if other, ok := taken[r.name]; ok {
			p.addf(r.path, "must differ from %s", other)
		}
		taken[r.name] = r.path
	}
}

// validatePKCS11 checks the PKCS#11 helper's socket and the wrapping key.
func (c *Config) validatePKCS11(p *problems) {
	if s := c.Signing.PKCS11.Socket; s == "" {
		p.addf("signing.pkcs11.socket", "must be set for the pkcs11 backend")
	} else if !filepath.IsAbs(s) {
		p.addf("signing.pkcs11.socket", "must be an absolute path")
	}
	if w := c.Signing.PKCS11.WrapKey; w != "" && !keyPattern.MatchString(w) {
		p.addf("signing.pkcs11.wrapKey", "must be lower-case letters, digits and hyphens")
	}
}

// validateOIDC checks an OpenID Connect provider: an https issuer, a
// client, and a callback on the server's public URL.
func (c *Config) validateOIDC(p *problems) {
	o := c.Auth.Studio.OIDC
	if u, err := url.Parse(o.Issuer); err != nil || u.Scheme != "https" || u.Host == "" {
		p.addf("auth.studio.oidc.issuer", "must be an https URL")
	}
	if o.ClientID == "" {
		p.addf("auth.studio.oidc.clientID", "must be set")
	}
	if o.ClientSecret == "" {
		p.addf("auth.studio.oidc.clientSecret", "must be set; use PLUX_AUTH_STUDIO_OIDC_CLIENT_SECRET")
	}
	if u, err := url.Parse(o.RedirectURL); err != nil || u.Scheme != "https" || u.Host == "" {
		p.addf("auth.studio.oidc.redirectURL", "must be an https URL registered with the provider")
	}
}

// keyPattern is the form of a key reference (SEC-120).
var keyPattern = regexp.MustCompile(`^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$`)

func (c *Config) validateAuth(p *problems) {
	s := c.Auth.Studio
	oidc := s.OIDC != (OIDC{})
	if oidc {
		c.validateOIDC(p)
	}
	if !s.AllowPasswordLogin && !oidc {
		p.addf("auth.studio.allowPasswordLogin", "must be true when no OIDC provider is configured, or nobody can sign in")
	}
	if s.CookieDomain != "" {
		p.addf("auth.studio.cookieDomain", "must be empty: the __Host- prefix of the session cookie forbids a Domain attribute (SEC-101)")
	}
	for i, m := range s.MFARequiredFor {
		p.oneOf("auth.studio.mfaRequiredFor["+strconv.Itoa(i)+"]", m, "publish", "approve", "keys", "members")
	}
	for _, m := range []string{"publish", "approve", "keys", "members"} {
		if !slices.Contains(s.MFARequiredFor, m) {
			p.addf("auth.studio.mfaRequiredFor", "must include %q: SEC-100 makes a second factor mandatory for it", m)
		}
	}
	p.positive("auth.studio.sessionTTL", int64(s.SessionTTL))
	validateAccessTokenTTL(p, c.Auth.Device.AccessTokenTTL.Duration())
	p.positive("auth.ci.tokenTTL", int64(c.Auth.CI.TokenTTL))
	for i, is := range c.Auth.CI.Issuers {
		path := "auth.ci.issuers[" + strconv.Itoa(i) + "]"
		if is.Issuer == "" {
			p.addf(path+".issuer", "must be set")
		} else {
			checkURL(p, path+".issuer", is.Issuer)
		}
		if is.Audience == "" {
			p.addf(path+".audience", "must be set, so a token minted for another service cannot be replayed here")
		}
		if is.SubjectPattern == "" {
			p.addf(path+".subjectPattern", "must be set, so that any workload of the issuer cannot exchange a token")
		}
	}
}

func (c *Config) validateObservability(p *problems) {
	p.oneOf("observability.logLevel", c.Observability.LogLevel, "debug", "info", "warn", "error")
	p.oneOf("observability.logFormat", c.Observability.LogFormat, "json", "text")
	if c.Observability.OTLPEndpoint != "" {
		checkURL(p, "observability.otlpEndpoint", c.Observability.OTLPEndpoint)
	}
	if r := c.Observability.TraceSampleRatio; r < 0 || r > 1 {
		p.addf("observability.traceSampleRatio", "must be between 0 and 1")
	}
}

func (c *Config) validateTelemetry(p *problems) {
	if p.oneOf("telemetry.store", c.Telemetry.Store, "postgres", "clickhouse") && c.Telemetry.Store == "clickhouse" {
		p.addf("telemetry.store", "clickhouse arrives in P9 (ANL-010)")
	}
	p.positive("telemetry.retentionDays", int64(c.Telemetry.RetentionDays))
	p.positive("telemetry.queueMaxEntries", int64(c.Telemetry.QueueMaxEntries))
	if _, err := time.LoadLocation(c.Telemetry.TimeZone); err != nil || c.Telemetry.TimeZone == "" || c.Telemetry.TimeZone == "Local" {
		p.addf("telemetry.timeZone", "%q is not an IANA time zone such as UTC or Europe/Berlin", c.Telemetry.TimeZone)
	}
	start, end := c.Telemetry.MaintenanceWindow.Start, c.Telemetry.MaintenanceWindow.End
	for _, f := range []struct{ path, value string }{{"telemetry.maintenanceWindow.start", start}, {"telemetry.maintenanceWindow.end", end}} {
		if _, err := time.Parse("15:04", f.value); err != nil {
			p.addf(f.path, "%q is not a time of day as HH:MM", f.value)
		}
	}
	if start == end {
		p.addf("telemetry.maintenanceWindow", "the window must not be empty: start and end are both %q", start)
	}
}

// validateLimits checks the installation-level tightenings against the
// registry: a key must exist, be settable at the installation scope, and
// only ever tighten (LIM-001, LIM-002).
func (c *Config) validateLimits(p *problems) {
	_, errs := c.resolveLimits()
	p.errs = append(p.errs, errs...)
}

// LimitSet returns the installation-level limits: the registry defaults
// with every configured tightening applied (LIM-001). Validate reports the
// same problems, so a validated configuration never fails here.
func (c *Config) LimitSet() (limits.Set, error) {
	set, errs := c.resolveLimits()
	return set, errors.Join(errs...)
}

// resolveLimits applies the configured tightenings in key order and
// returns the resulting set together with every problem it found.
func (c *Config) resolveLimits() (limits.Set, []error) {
	keys := make([]string, 0, len(c.Limits))
	for k := range c.Limits {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	set := limits.Defaults()
	var errs []error
	for _, k := range keys {
		path := "limits." + k
		def, ok := limits.Lookup(limits.Key(k))
		if !ok {
			errs = append(errs, fmt.Errorf("%s: is not a limit of the registry (schema/limits.json)", path))
			continue
		}
		v, err := limitValue(def, c.Limits[k])
		if err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", path, err))
			continue
		}
		next, err := set.Tighten(def.Key, limits.ScopeInstallation, v)
		if err != nil {
			errs = append(errs, fmt.Errorf("%s: %s", path, strings.TrimPrefix(err.Error(), "limits.Tighten: ")))
			continue
		}
		set = next
	}
	return set, errs
}

// limitValue reads a configured limit in the unit of its definition:
// sizes accept a unit suffix, everything else is a plain number.
func limitValue(def limits.Definition, s string) (int64, error) {
	if def.Unit == limits.UnitBytes {
		b, err := ParseBytes(s)
		return b.Int64(), err
	}
	v, err := strconv.ParseInt(strings.TrimSpace(s), 10, 64)
	if err != nil {
		return 0, fmt.Errorf("must be a whole number")
	}
	return v, nil
}

func (c *Config) validateRetention(p *problems) {
	p.positive("retention.aiProposalDays", int64(c.Retention.AIProposalDays))
	p.positive("retention.auditYears", int64(c.Retention.AuditYears))
	p.positive("retention.developmentReleaseDays", int64(c.Retention.DevelopmentReleaseDays))
	if c.Retention.SnapshotDays < 90 {
		p.addf("retention.snapshotDays", "must be at least 90: snapshots are retained for at least 90 days (SRV-031)")
	}
	if c.Retention.TrashDays < 30 {
		p.addf("retention.trashDays", "must be at least 30: deleted items are restorable for 30 days (GOV-031)")
	}
}

// checkURL records a problem unless s is an absolute URL.
func checkURL(p *problems, path, s string) {
	u, err := url.Parse(s)
	if err != nil || u.Scheme == "" || u.Host == "" {
		p.addf(path, "%q is not an absolute URL", s)
	}
}

// validateAssets checks the malware scanner's address and the SVG
// compiler's paths.
func (c *Config) validateAssets(p *problems) {
	if svgc := c.Assets.SVGCompiler; svgc != "" {
		if !filepath.IsAbs(svgc) {
			p.addf("assets.svgCompiler", "must be an absolute path")
		}
		if !filepath.IsAbs(c.Assets.PathOps) {
			p.addf("assets.pathOps", "must be an absolute path when assets.svgCompiler is set")
		}
	}
	s := c.Assets.MalwareScanner
	if s == "" {
		return
	}
	u, err := url.Parse(s)
	switch {
	case err != nil:
		p.addf("assets.malwareScanner", "must be tcp://host:port or unix:///path")
	case u.Scheme == "tcp" && u.Host != "":
	case u.Scheme == "unix" && u.Path != "":
	default:
		p.addf("assets.malwareScanner", "must be tcp://host:port or unix:///path")
	}
}

// validateAccessTokenTTL keeps the installation default of the
// accessTokenLifetime setting inside the bounds the registry gives that
// setting (SEC-020).
func validateAccessTokenTTL(p *problems, ttl time.Duration) {
	s, ok := settings.Lookup(settings.AccessTokenLifetime)
	if !ok {
		p.addf("auth.device.accessTokenTTL", "the %s setting is not in the registry", settings.AccessTokenLifetime)
		return
	}
	lo, hi := time.Duration(s.Min)*time.Second, time.Duration(s.Max)*time.Second
	if ttl < lo || ttl > hi {
		p.addf("auth.device.accessTokenTTL", "must be between %s and %s", lo, hi)
	}
}

// appIDPattern is the canonical text form of an app identifier.
var appIDPattern = regexp.MustCompile(`^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$`)

// validateAttestation checks the per-app attestation trust. The Play
// Console keys are decoded where they are used; here they only have to
// come as a pair.
func (c *Config) validateAttestation(p *problems) {
	c.validateFraudReceipt(p)
	if f := c.Attestation.Android.StatusListFile; f != "" {
		raw, err := os.ReadFile(f) //nolint:gosec // the operator names the file
		if err != nil {
			p.addf("attestation.android.statusListFile", "cannot be read: %v", err)
		} else if _, err := keyattest.ParseRevocations(raw); err != nil {
			p.addf("attestation.android.statusListFile", "is not an attestation status list")
		}
	}
	for _, id := range slices.Sorted(maps.Keys(c.Attestation.Apps)) {
		a := c.Attestation.Apps[id]
		path := "attestation.apps[" + id + "]"
		if !appIDPattern.MatchString(id) {
			p.addf(path, "the key must be an app identifier (a UUID)")
		}
		for i, d := range a.AndroidCertDigests {
			if raw, err := hex.DecodeString(d); err != nil || len(raw) != sha256.Size {
				p.addf(path+".androidCertDigests["+strconv.Itoa(i)+"]", "must be the hex SHA-256 digest of a certificate")
			}
		}
		if (a.PlayIntegrityDecryptionKey == "") != (a.PlayIntegrityVerificationKey == "") {
			p.addf(path+".playIntegrityDecryptionKey", "and playIntegrityVerificationKey must be set together")
		}
		if a.PlayIntegrityDecryptionKey != "" && len(a.AndroidPackages) == 0 {
			p.addf(path+".androidPackages", "must name the app's packages when Play Integrity is configured")
		}
	}
}

// appleIDPattern is the form of an Apple Team ID and of an App Store
// Connect key ID.
var appleIDPattern = regexp.MustCompile(`^[0-9A-Z]{10}$`)

// validateFraudReceipt checks the fraud-metric receipt settings: enabled
// needs both identifiers, and any identifier given must be well formed
// (SEC-007).
func (c *Config) validateFraudReceipt(p *problems) {
	f := c.Attestation.Apple.FraudReceipt
	const path = "attestation.apple.fraudReceipt"
	if f.Enabled && f.KeyID == "" {
		p.addf(path+".keyID", "is required when the fraud receipt is enabled")
	}
	if f.Enabled && f.TeamID == "" {
		p.addf(path+".teamID", "is required when the fraud receipt is enabled")
	}
	if f.KeyID != "" && !appleIDPattern.MatchString(f.KeyID) {
		p.addf(path+".keyID", "must be ten uppercase letters and digits")
	}
	if f.TeamID != "" && !appleIDPattern.MatchString(f.TeamID) {
		p.addf(path+".teamID", "must be ten uppercase letters and digits")
	}
}

// validateGateway checks the extra authorities the gateway trusts.
func (c *Config) validateGateway(p *problems) {
	if c.Gateway.UpstreamCAFile == "" {
		return
	}
	pem, err := os.ReadFile(c.Gateway.UpstreamCAFile) //nolint:gosec // the operator names the file
	if err != nil {
		p.addf("gateway.upstreamCAFile", "cannot be read: %v", err)
		return
	}
	if !x509.NewCertPool().AppendCertsFromPEM(pem) {
		p.addf("gateway.upstreamCAFile", "holds no PEM certificate")
	}
}

// validateStudioBaseURL checks Studio's own URL: https, or http on a
// loopback host (a browser's secure context), and on the host of
// server.publicBaseURL or a subdomain of it, which is the WebAuthn relying
// party security keys are registered for (SEC-100, SEC-103).
func (c *Config) validateStudioBaseURL(p *problems) {
	s := c.Server.StudioBaseURL
	if s == "" {
		return
	}
	const path = "server.studioBaseURL"
	u, err := url.Parse(s)
	if err != nil || u.Scheme == "" || u.Hostname() == "" {
		p.addf(path, "%q is not an absolute URL", s)
		return
	}
	switch {
	case u.Scheme == "https":
	case c.Server.Production:
		p.addf(path, "%q must be https in production", s)
	case u.Scheme != "http" || !isLoopbackHost(u.Hostname()):
		p.addf(path, "%q must be https, or http on localhost outside production", s)
	}
	if u.User != nil || (u.Path != "" && u.Path != "/") || u.RawQuery != "" || u.Fragment != "" {
		p.addf(path, "%q must be an origin only: no credentials, path, query or fragment", s)
	}
	public, err := url.Parse(c.Server.PublicBaseURL)
	if err != nil || public.Hostname() == "" {
		return
	}
	rp, host := public.Hostname(), u.Hostname()
	if host != rp && !strings.HasSuffix(host, "."+rp) {
		p.addf(path, "the host %q must be %q or a subdomain of it, the relying party of security keys", host, rp)
	}
}

// isLoopbackHost reports whether host names this machine.
func isLoopbackHost(host string) bool {
	if host == "localhost" {
		return true
	}
	ip, err := netip.ParseAddr(host)
	return err == nil && ip.IsLoopback()
}
