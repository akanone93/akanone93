// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
)

// manifest is what a server runtime reads of a signed manifest (REL-030).
// The writer's type is in the api role's package, which this role may not
// depend on (L-8).
type manifest struct {
	Type            string       `json:"type"`
	SpecVersion     int          `json:"specVersion"`
	Version         int64        `json:"version"`
	App             string       `json:"app"`
	Environment     string       `json:"environment"`
	Channel         string       `json:"channel"`
	ReleaseSequence int64        `json:"releaseSequence"`
	AppBundle       bundleRef    `json:"appBundle"`
	Plugins         []pluginRef  `json:"plugins"`
	Control         switches     `json:"control"`
	Config          *configRef   `json:"config"`
	Development     *development `json:"developmentSession"`
}

// bundleRef names a bundle by its hash.
type bundleRef struct {
	Hash             string   `json:"hash"`
	Size             int64    `json:"size"`
	RequiredFeatures []string `json:"requiredFeatures"`
}

type pluginRef struct {
	Key string `json:"key"`
	bundleRef
}

// switches are the kill switches a manifest carries beside those of the
// control document.
type switches struct {
	KillSwitches  []string `json:"killSwitches"`
	AppKillSwitch bool     `json:"appKillSwitch"`
}

type configRef struct {
	Version int64  `json:"version"`
	SHA256  string `json:"sha256"`
}

// development marks the manifest of a development session.
type development struct{}

// manifestSpec is the version of the manifest this runtime reads.
const manifestSpec = 1

// parseManifest reads the signed part of a manifest whose signatures have
// been verified, and checks that it is a release of the channel that was
// asked about.
func parseManifest(signed []byte, at place, channel string) (manifest, error) {
	var m manifest
	if err := json.Unmarshal(signed, &m); err != nil {
		return manifest{}, unverified("the manifest is not of the expected form")
	}
	switch {
	case m.Type != "manifest" || m.SpecVersion != manifestSpec || m.ReleaseSequence < 1:
		return manifest{}, unverified("the manifest is not of a kind this runtime reads")
	case m.App != at.app || m.Environment != at.key || m.Channel != channel:
		return manifest{}, unverified("the manifest is for another channel than the one asked about")
	case m.Development != nil:
		return manifest{}, unverified("the manifest is a development session's, not a release's (SEC-056)")
	}
	return m, nil
}

// bundles returns the app's bundle, under the empty key, and the plugins'.
func (m manifest) bundles() []pluginRef {
	return append([]pluginRef{{bundleRef: m.AppBundle}}, m.Plugins...)
}

// content identifies what a release runs: every bundle with its key.
func (m manifest) content() [sha256.Size]byte {
	h := sha256.New()
	for _, b := range m.bundles() {
		_, _ = h.Write([]byte(b.Key + "\n" + b.Hash + "\n"))
	}
	return [sha256.Size]byte(h.Sum(nil))
}

// sealed reports whether the bundle is confidential (SEC-053).
func (b bundleRef) sealed() bool {
	return slices.Contains(b.RequiredFeatures, bundle.FeatureConfidential)
}

// parseHash reads a "sha256:<hex>" reference.
func parseHash(ref string) (sum [sha256.Size]byte, ok bool) {
	digits, ok := strings.CutPrefix(ref, "sha256:")
	if !ok {
		return sum, false
	}
	raw, err := hex.DecodeString(digits)
	if err != nil || len(raw) != len(sum) {
		return sum, false
	}
	return [sha256.Size]byte(raw), true
}

// Settings are the security settings an environment's configuration gives a
// runtime: the defaults of its profile with its overrides on top (SEC-182).
// Its zero value is the standard profile.
type Settings struct {
	version   int64
	profile   settings.Profile
	overrides map[settings.Key]settings.Value
}

// Version is the version of the configuration, 0 for the built-in defaults.
func (s Settings) Version() int64 { return s.version }

// Profile is the profile the defaults come from.
func (s Settings) Profile() settings.Profile {
	if s.profile == "" {
		return settings.Standard
	}
	return s.profile
}

// Get returns the value in force of a setting; false for one that is not in
// the registry. A setting that does not travel to devices has its profile's
// default here, because the api role enforces it.
func (s Settings) Get(k settings.Key) (settings.Value, bool) {
	if v, ok := s.overrides[k]; ok {
		return v, true
	}
	def, ok := settings.Lookup(k)
	if !ok {
		return settings.Value{}, false
	}
	return def.Defaults.For(s.Profile())
}

// configDepth bounds the nesting of a security configuration.
const configDepth = 8

// readSettings checks the configuration against the hash the signed manifest
// pins before it reads it. As on a device, an unknown profile is the standard
// one, and an override that names no setting it knows, or has the wrong type,
// is ignored.
func readSettings(ref *configRef, raw []byte) (Settings, error) {
	if ref == nil {
		return Settings{}, nil
	}
	want, ok := parseHash(ref.SHA256)
	sum := sha256.Sum256(raw)
	if !ok || subtle.ConstantTimeCompare(sum[:], want[:]) != 1 {
		return Settings{}, plxerr.Wrap(plxerr.SecurityConfigHashMismatch, errUnverified, "the security configuration does not have the hash the manifest names")
	}
	if _, err := jcs.Parse(raw, configDepth); err != nil {
		return Settings{}, unverified("the security configuration is not of the expected form")
	}
	var doc struct {
		Profile   settings.Profile           `json:"profile"`
		Overrides map[string]json.RawMessage `json:"overrides"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		return Settings{}, unverified("the security configuration is not of the expected form")
	}
	out := Settings{version: ref.Version, profile: doc.Profile, overrides: map[settings.Key]settings.Value{}}
	if _, known := (settings.Defaults{}).For(doc.Profile); !known {
		out.profile = settings.Standard
	}
	for name, value := range doc.Overrides {
		def, ok := settings.Lookup(settings.Key(name))
		if !ok {
			continue
		}
		if v, ok := readValue(def.Type, value); ok {
			out.overrides[def.Key] = v
		}
	}
	return out, nil
}

// readValue reads the value of a setting of a type.
func readValue(t settings.Type, raw []byte) (settings.Value, bool) {
	if bytes.Equal(raw, []byte("null")) {
		return settings.Value{}, false
	}
	switch t {
	case settings.TypeBool:
		var v bool
		err := json.Unmarshal(raw, &v)
		return settings.BoolValue(v), err == nil
	case settings.TypeSeconds, settings.TypeCount:
		var v int64
		err := json.Unmarshal(raw, &v)
		return settings.IntValue(v), err == nil
	default:
		var v string
		err := json.Unmarshal(raw, &v)
		return settings.TextValue(v), err == nil
	}
}
