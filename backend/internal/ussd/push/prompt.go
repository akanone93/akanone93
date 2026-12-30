// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"slices"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Prompt asks a person to do or to confirm something, from a server of the
// app.
type Prompt struct {
	// App is an identifier and Environment the key of an environment.
	App, Environment string
	// Use is what the push is for; empty is UseServerPrompt.
	Use Use
	// To is the person's number in E.164, or EndUser their end-user ID: one
	// of the two.
	To, EndUser string
	// Plugin and Page name a page of the live release by its key or route,
	// and Params are its parameters as text.
	Plugin, Page string
	Params       map[string]string
	// PIN says that the session may ask for the PIN.
	PIN            bool
	IdempotencyKey string
}

// Prompt queues a push for a server of the app and returns its identifier. It
// needs ussd.push.manage. A server signs in with a workload identity, which
// has no step-up to show; a person needs a fresh one.
func (s *Service) Prompt(ctx context.Context, p auth.Principal, in Prompt) (string, error) {
	if err := p.AuthorizeEnvironment(auth.USSDPushManage, in.App, in.Environment); err != nil {
		return "", fmt.Errorf("push: %w", err)
	}
	if s.o.Documents == nil {
		return "", unavailable("this server starts no sessions")
	}
	if (in.To == "") == (in.EndUser == "") {
		return "", invalid("a prompt names either a number or an end user")
	}
	if in.Use == "" {
		in.Use = UseServerPrompt
	}
	out := Request{
		Scope: Scope{Organization: p.OrganizationID, App: in.App}, Use: in.Use, To: in.To,
		Plugin: in.Plugin, Page: in.Page, Params: in.Params, PIN: in.PIN, IdempotencyKey: in.IdempotencyKey, Actor: p.Actor(),
	}
	err := s.inOrg(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		env, err := find(ctx, tx, in.App, in.Environment)
		if err != nil {
			return err
		}
		out.Environment = storage.ID(env.ID)
		out.Capabilities, err = s.live(ctx, tx, env, in)
		return err
	})
	if err != nil {
		return "", err
	}
	if in.EndUser != "" {
		if s.o.People == nil {
			return "", unavailable("this server does not know the numbers of end users; name the number")
		}
		if out.To, err = s.o.People.NumberOf(ctx, out.Scope, in.EndUser); err != nil {
			return "", fmt.Errorf("push: find the end user: %w", err)
		}
	}
	return s.Send(ctx, nil, out)
}

// noPage refuses a page the live release does not offer.
func noPage() error {
	return plxerr.New(plxerr.ResourceNotFound, "the live release of the environment offers no such page on USSD")
}

// live checks a prompt against the newest release a channel of the
// environment serves, and returns what its plugin may send.
func (s *Service) live(ctx context.Context, tx pgx.Tx, env dbgen.Environment, in Prompt) ([]schema.MessagingCapability, error) {
	q := dbgen.New(tx)
	release, err := q.LiveSmsRelease(ctx, dbgen.LiveSmsReleaseParams{AppID: env.AppID, EnvironmentID: env.ID})
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, noPage()
	}
	if err != nil {
		return nil, fmt.Errorf("push: find the live release: %w", err)
	}
	versions, err := q.ListReleaseVersions(ctx, release.ID)
	if err != nil {
		return nil, fmt.Errorf("push: list the plugins of the release: %w", err)
	}
	var app, plugin fs.FS
	for _, v := range versions {
		switch v.PluginKey {
		case "":
			app, err = s.sources(ctx, tx, in.App, v)
		case in.Plugin:
			plugin, err = s.sources(ctx, tx, in.App, v)
		}
		if err != nil {
			return nil, err
		}
	}
	if app == nil || plugin == nil {
		return nil, noPage()
	}
	page, err := pageOf(plugin, in.Plugin, in.Page)
	if err != nil {
		return nil, err
	}
	if err := checkParams(page.Params, in.Params); err != nil {
		return nil, err
	}
	return capabilities(app, plugin, in.Plugin)
}

// sources reads the documents a version was compiled from.
func (s *Service) sources(ctx context.Context, tx pgx.Tx, app string, v dbgen.PluginVersion) (fs.FS, error) {
	snapshots := make([]string, 0, len(v.Sources))
	for _, id := range v.Sources {
		snapshots = append(snapshots, storage.ID(id))
	}
	if len(snapshots) == 0 {
		snapshots = append(snapshots, storage.ID(v.SourceSnapshotID))
	}
	fsys, err := s.o.Documents.SourceFiles(ctx, tx, app, snapshots)
	if err != nil {
		return nil, fmt.Errorf("push: %w", err)
	}
	return fsys, nil
}

// pageOf finds a page of a plugin by its key or route. A plugin or page the
// app does not offer on USSD is not found (CHN-007, CHN-008).
func pageOf(fsys fs.FS, plugin, name string) (schema.PageDocument, error) {
	none := schema.PageDocument{}
	owner, err := document[schema.PluginDocument](fsys, path.Join("plugins", plugin, "plugin.json"))
	if err != nil {
		return none, err
	}
	if owner.Channels == nil || owner.Channels.Ussd == nil || !owner.Channels.Ussd.Enabled {
		return none, noPage()
	}
	files, err := fs.Glob(fsys, path.Join("plugins", plugin, "pages", "*.page.json"))
	if err != nil {
		return none, fmt.Errorf("push: list the pages: %w", err)
	}
	for _, file := range files {
		page, err := document[schema.PageDocument](fsys, file)
		if err != nil {
			return none, err
		}
		if name == "" || page.Key != name && page.Route != name {
			continue
		}
		if c := page.Channels; c != nil && c.Ussd != nil && c.Ussd.Exclude != nil && *c.Ussd.Exclude {
			return none, noPage()
		}
		return page, nil
	}
	return none, noPage()
}

// checkParams holds the parameters to those the page declares. The runtime
// reads them by their types when the page opens. No refusal shows a value.
func checkParams(declared []schema.Param, given map[string]string) error {
	for name := range given {
		if !slices.ContainsFunc(declared, func(p schema.Param) bool { return p.Name == name }) {
			return invalid("the page declares no parameter with one of the given names")
		}
	}
	for _, p := range declared {
		if _, ok := given[p.Name]; !ok && p.Required != nil && *p.Required && len(p.Default) == 0 {
			return invalid("the parameter %s of the page is missing", p.Name)
		}
	}
	return nil
}

// capabilities returns the messaging capabilities a plugin declares and the
// app approves.
func capabilities(app, plugin fs.FS, key string) ([]schema.MessagingCapability, error) {
	owner, err := document[schema.AppDocument](app, "app.json")
	if err != nil {
		return nil, err
	}
	doc, err := document[schema.PluginDocument](plugin, path.Join("plugins", key, "plugin.json"))
	if err != nil {
		return nil, err
	}
	if owner.Capabilities == nil || doc.Capabilities == nil {
		return nil, nil
	}
	var out []schema.MessagingCapability
	for _, c := range doc.Capabilities.Messaging {
		if slices.Contains(owner.Capabilities.Messaging, c) {
			out = append(out, c)
		}
	}
	return out, nil
}

// document decodes a source document.
func document[T any](fsys fs.FS, name string) (T, error) {
	var out T
	raw, err := fs.ReadFile(fsys, name)
	if err != nil {
		return out, fmt.Errorf("push: read %s: %w", name, err)
	}
	if err := json.Unmarshal(raw, &out); err != nil {
		return out, fmt.Errorf("push: decode %s: %w", name, err)
	}
	return out, nil
}
