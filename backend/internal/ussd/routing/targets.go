// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"encoding/json"
	"fmt"
	"io/fs"
	"strings"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// found is an app and an environment of the organisation.
type found struct{ app, env pgtype.UUID }

// channel is what an app offers on the USSD channel, by its current drafts:
// the plugins that are enabled for it and the routes of their pages.
type channel struct {
	plugins map[string]bool
	pages   map[string]bool
}

// finder finds the targets of one set of routes. It reads each app once,
// however many sub-codes lead to it.
type finder struct {
	tx       pgx.Tx
	drafts   Drafts
	apps     map[AppTarget]found
	channels map[string]channel
}

// app finds an app of the organisation in an environment.
func (f *finder) app(ctx context.Context, t AppTarget) (found, error) {
	if known, ok := f.apps[t]; ok {
		return known, nil
	}
	app, env, err := environment(ctx, f.tx, t)
	if err != nil {
		return found{}, err
	}
	f.apps[t] = found{app: app, env: env}
	return f.apps[t], nil
}

// check refuses a sub-code whose plugin or page the app does not offer on
// the channel (USSD-013).
func (f *finder) check(ctx context.Context, c SubCode) error {
	if c.Plugin == "" && c.Route == "" {
		return nil
	}
	ch, ok := f.channels[c.App.App]
	if !ok {
		files, err := f.drafts.DraftFiles(ctx, f.tx, c.App.App)
		if err != nil {
			return fmt.Errorf("routing: read the drafts: %w", err)
		}
		if ch, err = channelOf(files); err != nil {
			return err
		}
		f.channels[c.App.App] = ch
	}
	if c.Plugin != "" && !ch.plugins[c.Plugin] {
		return invalidTarget(c.Code, "opens a plugin that the app does not have or has not enabled for USSD")
	}
	if c.Route != "" && !ch.pages[c.Route] {
		return invalidTarget(c.Code, "opens a page that the app does not have or that is excluded from USSD")
	}
	return nil
}

// channelOf reads what a project offers on the channel. It decodes only the
// members it needs, so that a fault elsewhere in a draft, which its author is
// still working on, does not stop a route to a sound page.
func channelOf(files fs.FS) (channel, error) {
	out := channel{plugins: map[string]bool{}, pages: map[string]bool{}}
	manifests, err := fs.Glob(files, "plugins/*/plugin.json")
	if err != nil {
		return channel{}, fmt.Errorf("routing: list the plugins: %w", err)
	}
	for _, path := range manifests {
		var plugin struct {
			Channels *schema.PluginChannels `json:"channels"`
		}
		if !decode(files, path, &plugin) || plugin.Channels == nil || plugin.Channels.Ussd == nil || !plugin.Channels.Ussd.Enabled {
			continue
		}
		dir := strings.TrimSuffix(path, "/plugin.json")
		out.plugins[strings.TrimPrefix(dir, "plugins/")] = true
		pages, err := fs.Glob(files, dir+"/pages/*.page.json")
		if err != nil {
			return channel{}, fmt.Errorf("routing: list the pages: %w", err)
		}
		for _, path := range pages {
			var page struct {
				Route    string               `json:"route"`
				Channels *schema.PageChannels `json:"channels"`
			}
			if decode(files, path, &page) && page.Route != "" && !excluded(page.Channels) {
				out.pages[page.Route] = true
			}
		}
	}
	return out, nil
}

// decode reads a draft document; a document that cannot be read offers
// nothing.
func decode(files fs.FS, path string, into any) bool {
	data, err := fs.ReadFile(files, path)
	return err == nil && json.Unmarshal(data, into) == nil
}

// excluded reports whether a page leaves itself out of the channel (CHN-008).
func excluded(c *schema.PageChannels) bool {
	return c != nil && c.Ussd != nil && c.Ussd.Exclude != nil && *c.Ussd.Exclude
}
