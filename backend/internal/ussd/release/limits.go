// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"maps"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// sizesOfABundle begins the keys that are checked when a release is made.
const sizesOfABundle = "bundle."

// appRef names an app in an environment.
type appRef struct{ organization, app, environment string }

// bounds are the limits in force for an app.
type bounds struct {
	set limits.Set
	// lowered lists what differs from the installation's, so that two bounds
	// can be compared.
	lowered string
}

// tighten applies what the api role says an organisation or an app has
// lowered (LIM-002). An api role of a newer version may know more limits than
// this process, and its installation may be configured with higher ones. Such
// a value changes nothing here, and neither does one the registry does not
// allow: it is no reason to stop serving the app.
//
// The sizes of a bundle are checked when a release is made. Here they stay
// those of the installation, because a release that was published under higher
// ones is still the one people are to be served.
func tighten(installation limits.Set, values map[string]int64) bounds {
	out := bounds{set: installation}
	for _, name := range slices.Sorted(maps.Keys(values)) {
		key, value := limits.Key(name), values[name]
		def, ok := limits.Lookup(key)
		if !ok || value >= installation.Get(key) || strings.HasPrefix(name, sizesOfABundle) {
			continue
		}
		scope := limits.ScopeApp
		if def.Scopes&scope == 0 {
			scope = limits.ScopeOrganization
		}
		set, err := out.set.Tighten(key, scope, value)
		if err != nil {
			continue
		}
		out.set = set
		out.lowered += name + "=" + strconv.FormatInt(value, 10) + " "
	}
	return out
}

// boundsOf returns the limits of the apps that have any of their own. The
// environments of an app share one set.
func boundsOf(installation limits.Set, all []*runtimepb.Environment) map[appRef]bounds {
	out := map[appRef]bounds{}
	apps := map[string]bounds{}
	for _, e := range all {
		if len(e.GetLimits()) == 0 {
			continue
		}
		b, ok := apps[e.GetAppId()]
		if !ok {
			b = tighten(installation, e.GetLimits())
			apps[e.GetAppId()] = b
		}
		out[appRef{e.GetOrganizationId(), e.GetAppId(), e.GetEnvironmentId()}] = b
	}
	return out
}

// Limits returns the limits in force for an app: the installation's, lowered
// by what its organisation or the app itself has set (LIM-002). They are those
// of the last list of environments, and the installation's for an app that is
// not on it. It takes no lock, so it may be asked with every event.
func (r *Releases) Limits(organization, app, environment string) limits.Set {
	return r.bounds(place{organization: organization, app: app, environment: environment}).set
}

func (r *Releases) bounds(at place) bounds {
	if all := r.client.places.bounds.Load(); all != nil {
		if b, ok := (*all)[appRef{at.organization, at.app, at.environment}]; ok {
			return b
		}
	}
	return bounds{set: r.limits}
}
