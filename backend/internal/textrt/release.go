// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"crypto/sha256"
	"crypto/subtle"
	"slices"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textpack"
)

// supportedFeatures are the features of the text channels this executor
// has, sorted (CHN-032).
var supportedFeatures = []string{"text.alternative.v1", "text.v1"}

// Bundle is the app or a plugin of a release.
type Bundle struct {
	// Key is the plugin's key; it is empty for the app.
	Key string
	// Hash is the bundle's hash in a manifest whose signature the caller has
	// verified.
	Hash [sha256.Size]byte
	Data []byte
}

// Source is a release as the store holds it.
type Source struct {
	App         Bundle
	Plugins     []Bundle
	Sequence    int64
	Environment string
}

// Options says how a release is read.
type Options struct {
	Limits limits.Set
	// Features reports whether this runtime has a feature a bundle requires
	// (BND-008). Without it a bundle may require none.
	Features func(string) bool
}

// Release is a signed release that is ready to run. It never changes, and
// any number of sessions use it at the same time.
type Release struct {
	sequence    int64
	environment string
	app         *appModel
	// plugins are those enabled on the channel, in the app's order.
	plugins []*pluginModel
	routes  map[string]*pageModel
	// supported are the app's languages, sorted.
	supported []string
	// sensitiveUser names the sensitive attributes of the user context.
	sensitiveUser map[string]bool
	limits        limits.Set
	size          int64
	// words are the app's texts by name, read when a session first needs
	// them for a gateway that writes the page of a secret.
	words func() (confirm.Pack, error)
}

// pack is the text pack of the app's bundle.
func (r *Release) pack() (confirm.Pack, error) { return r.words() }

// Open reads a release. Each bundle is compared with its signed hash before
// any of its content is read (SEC-052): the hash covers the directory, and
// the directory the hash of every section. A release that is not for this
// channel or needs a feature this executor lacks is PLX-4502.
func Open(src Source, o Options) (*Release, error) {
	return open(src, o, false)
}

// openForTest treats every plugin as enabled on the channel.
func openForTest(src Source, o Options) (*Release, error) {
	return open(src, o, true)
}

func open(src Source, o Options, everything bool) (*Release, error) {
	if o.Limits.IsZero() {
		o.Limits = limits.Defaults()
	}
	r := &Release{
		sequence: src.Sequence, environment: src.Environment, limits: o.Limits,
		routes: map[string]*pageModel{}, sensitiveUser: map[string]bool{},
	}
	b, err := verified(src.App, o)
	if err != nil {
		return nil, err
	}
	settings, err := channelSettings(b, "")
	if err != nil {
		return nil, err
	}
	if settings == nil && !everything {
		return nil, unavailable("the app is not enabled on the channel")
	}
	r.limits = tightened(o.Limits, b.Meta)
	app, shared, size, err := readApp(b, settings, src.Environment, o.Limits)
	if err != nil {
		return nil, err
	}
	r.app, r.size, r.supported = app, size, app.supported()
	r.words = func() (confirm.Pack, error) { return confirm.Pack{}, textpack.ErrNone }
	if textpack.Has(b) {
		// The bundle stays in memory for it.
		r.size += int64(len(src.App.Data))
		r.words = sync.OnceValues(func() (confirm.Pack, error) { return textpack.Of(b) })
	}
	for _, u := range app.user {
		if u.sensitive {
			r.sensitiveUser[u.name] = true
		}
	}
	if err := r.readPlugins(src.Plugins, b.Meta, shared, o, everything); err != nil {
		return nil, err
	}
	return r, nil
}

func unavailable(format string, args ...any) error {
	return plxerr.New(plxerr.TextReleaseUnavailable, format, args...) //nolint:wrapcheck // A new Plux error.
}

// verified checks a bundle against its signed hash and reads its container.
func verified(b Bundle, o Options) (*bundle.Bundle, error) {
	hash, err := bundle.HashOf(b.Data)
	if err != nil {
		return nil, plxerr.Wrap(plxerr.TextReleaseUnavailable, err, "bundle %q", b.Key)
	}
	if subtle.ConstantTimeCompare(hash[:], b.Hash[:]) != 1 {
		return nil, unavailable("bundle %q does not have the hash the manifest names", b.Key)
	}
	out, err := bundle.Read(b.Data, bundle.ReadOptions{Limits: o.Limits, Supports: o.Features})
	if err != nil {
		return nil, plxerr.Wrap(plxerr.TextReleaseUnavailable, err, "bundle %q", b.Key)
	}
	return out, nil
}

// channelSettings returns the bundle's settings for USSD, nil when it has
// none, and refuses those that need a feature this executor lacks.
func channelSettings(b *bundle.Bundle, key string) (*fbs.ChannelSettings, error) {
	for _, s := range items(b.Meta.ChannelsLength(), b.Meta.Channels) {
		if s.Channel() != fbs.TextChannelUssd {
			continue
		}
		for i := range s.FeaturesLength() {
			if f := string(s.Features(i)); !slices.Contains(supportedFeatures, f) {
				return nil, unavailable("bundle %q needs the channel feature %s, which this runtime lacks", key, f)
			}
		}
		return s, nil
	}
	return nil, nil
}

// readPlugins reads the plugins that are enabled on the channel, in the
// order the app lists them.
func (r *Release) readPlugins(from []Bundle, app *fbs.Meta, shared map[string]pxl.TypeSpec, o Options, everything bool) error {
	byID := map[string]*pluginModel{}
	for _, src := range from {
		b, err := verified(src, o)
		if err != nil {
			return err
		}
		settings, err := channelSettings(b, src.Key)
		if err != nil {
			return err
		}
		if settings == nil && !everything {
			continue
		}
		p, size, err := readPlugin(b, src.Key, settings, r.app, shared)
		if err != nil {
			return err
		}
		r.size += size
		byID[p.id] = p
	}
	return r.index(app, byID)
}

// index puts the enabled plugins in the app's order and finds their routes.
func (r *Release) index(app *fbs.Meta, byID map[string]*pluginModel) error {
	for _, u := range items(app.PluginsLength(), app.Plugins) {
		if p, ok := byID[idOf(u)]; ok {
			r.plugins = append(r.plugins, p)
		}
	}
	if len(r.plugins) == 0 {
		return unavailable("no plugin of the release is enabled on the channel")
	}
	for _, p := range r.plugins {
		for _, pg := range p.pages {
			if _, taken := r.routes[pg.route]; !taken && pg.route != "" {
				r.routes[pg.route] = pg
			}
		}
	}
	return nil
}

// Sequence is the release's number.
func (r *Release) Sequence() int64 { return r.sequence }

// Environment is the environment the release was opened for.
func (r *Release) Environment() string { return r.environment }

// AppID is the app's UUID.
func (r *Release) AppID() string { return r.app.id }

// Plugins are the keys of the plugins that are enabled on the channel, in
// the app's order.
func (r *Release) Plugins() []string {
	out := make([]string, len(r.plugins))
	for i, p := range r.plugins {
		out[i] = p.key
	}
	return out
}

// Size is about how many bytes of memory the release takes, for a cache to
// count.
func (r *Release) Size() int64 { return r.size }

// plugin finds an enabled plugin by its key.
func (r *Release) plugin(key string) (*pluginModel, bool) {
	for _, p := range r.plugins {
		if p.key == key {
			return p, true
		}
	}
	return nil, false
}

// page finds a page of an enabled plugin by its ID.
func (r *Release) page(id string) (*pageModel, bool) {
	for _, p := range r.plugins {
		if pg, ok := p.byPage[id]; ok {
			return pg, true
		}
	}
	return nil, false
}

// route finds a page by its route.
func (r *Release) route(name string) (*pageModel, bool) {
	pg, ok := r.routes[name]
	return pg, ok
}
