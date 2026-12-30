// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strings"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// AppTarget is an app in one environment, as a person names it: the app by
// its identifier and the environment by its key.
type AppTarget struct {
	App         string
	Environment string
}

// MenuEntry is an app in the menu of a shared short code (USSD-014).
type MenuEntry struct {
	App AppTarget
	// Label is the entry's text by language; an absent language has the
	// app's name.
	Label  map[string]string
	Hidden bool
}

// SubCode is what follows a short code and where it leads (USSD-013).
type SubCode struct {
	// Code is digits separated by stars, such as "1" or "2*5".
	Code string
	App  AppTarget
	// Plugin is the key of a plugin; empty opens the app's home menu.
	Plugin string
	// Route is the route of a page, in place of Plugin.
	Route string
}

// Routes is what a short code opens: one app or a menu of apps, and what its
// sub-codes lead to.
type Routes struct {
	ShortCodeID string
	// Version counts the changes; zero is a code nobody has routed.
	Version   int64
	App       *AppTarget
	Menu      []MenuEntry
	MenuTitle map[string]string
	SubCodes  []SubCode
}

// The kinds of a stored route.
const (
	kindRoot = "root"
	kindMenu = "menu"
	kindSub  = "sub"
)

// subCodeGroup is one level of a sub-code.
var subCodeGroup = regexp.MustCompile(`^[0-9]{1,6}$`)

// GetRoutes returns what a short code opens, without the apps that are barred
// to the caller. It needs ussd.view.
func (s *Service) GetRoutes(ctx context.Context, p auth.Principal, codeID string) (Routes, error) {
	if err := p.Authorize(auth.USSDView); err != nil {
		return Routes{}, fmt.Errorf("routing: %w", err)
	}
	uid, err := storage.UUID(codeID)
	if err != nil {
		return Routes{}, invalidID()
	}
	var out Routes
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		if _, err := dbgen.New(tx).GetShortCode(ctx, uid); err != nil {
			return readFailure(err)
		}
		out, err = readRoutes(ctx, tx, uid)
		return err
	})
	return out, err
}

// readRoutes reads the stored routes of a code.
func readRoutes(ctx context.Context, tx pgx.Tx, code pgtype.UUID) (Routes, error) {
	out := Routes{ShortCodeID: storage.ID(code)}
	q := dbgen.New(tx)
	set, err := q.GetShortCodeRouteSet(ctx, code)
	if errors.Is(err, pgx.ErrNoRows) {
		return out, nil
	}
	if err != nil {
		return Routes{}, fmt.Errorf("routing: read the routes: %w", err)
	}
	out.Version = set.Version
	if out.MenuTitle, err = textMap(set.MenuTitle); err != nil {
		return Routes{}, err
	}
	rows, err := q.ListShortCodeRoutes(ctx, code)
	if err != nil {
		return Routes{}, fmt.Errorf("routing: read the routes: %w", err)
	}
	for _, r := range rows {
		app := AppTarget{App: storage.ID(r.AppID), Environment: r.EnvironmentKey}
		switch r.Kind {
		case kindRoot:
			out.App = &app
		case kindMenu:
			label, err := textMap(r.Label)
			if err != nil {
				return Routes{}, err
			}
			out.Menu = append(out.Menu, MenuEntry{App: app, Label: label, Hidden: r.Hidden})
		case kindSub:
			out.SubCodes = append(out.SubCodes, SubCode{Code: r.SubCode, App: app, Plugin: r.PluginKey, Route: r.Route})
		}
	}
	return out, nil
}

// SetRoutes replaces the routes of a short code. in.Version is the version it
// replaces, zero for the first; PLX-1030 when they changed since, PLX-3201
// when a target cannot be opened. It needs ussd.shortcodes.manage (USSD-013).
func (s *Service) SetRoutes(ctx context.Context, p auth.Principal, in Routes) (Routes, error) {
	if err := p.Authorize(auth.USSDShortCodesManage); err != nil {
		return Routes{}, fmt.Errorf("routing: %w", err)
	}
	var out Routes
	// The transaction starts without the person, so that it sees the routes to
	// apps that are barred to them: replacing the set would drop those unseen.
	err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		code, err := lockCode(ctx, tx, in.ShortCodeID)
		if err != nil {
			return err
		}
		cur, err := readRoutes(ctx, tx, code.ID)
		if err != nil {
			return err
		}
		if barred(p, cur) || barred(p, in) {
			return plxerr.New(plxerr.PermissionDenied, "a route leads to an app you may not route short codes to")
		}
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}); err != nil {
			return fmt.Errorf("routing: %w", err)
		}
		if cur.Version != in.Version {
			return plxerr.New(plxerr.RevisionConflict, "the routes are at version %d, not %d; read them again", cur.Version, in.Version)
		}
		set, err := s.limits(ctx, tx, p.OrganizationID)
		if err != nil {
			return err
		}
		if err := in.check(set); err != nil {
			return err
		}
		if err := s.replaceRoutes(ctx, tx, p, code, in); err != nil {
			return err
		}
		if out, err = readRoutes(ctx, tx, code.ID); err != nil {
			return err
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.ShortCodeRoutesSet, targetCode, in.ShortCodeID, name(code)+": "+out.summary())
	})
	return out, err //nolint:wrapcheck // wrapped above
}

// replaceRoutes writes the routes of a code and tells the environments that
// had one, or have one now.
func (s *Service) replaceRoutes(ctx context.Context, tx pgx.Tx, p auth.Principal, code dbgen.ShortCode, in Routes) error {
	before, err := environments(ctx, tx, code.ID)
	if err != nil {
		return err
	}
	if err := s.writeRoutes(ctx, tx, p, code, in); err != nil {
		return err
	}
	after, err := environments(ctx, tx, code.ID)
	if err != nil {
		return err
	}
	return s.changed(ctx, tx, p.OrganizationID, append(before, after...)...)
}

// barred reports whether a restriction keeps the caller out of an app a route
// leads to. ussd.shortcodes.manage belongs to the organisation, so no
// restriction on an app removes it; app.read is what one takes away (GOV-006).
func barred(p auth.Principal, r Routes) bool {
	excluded := p.ExcludedApps(auth.AppRead)
	return slices.ContainsFunc(r.targets(), func(t AppTarget) bool { return slices.Contains(excluded, t.App) })
}

// targets returns the app of every route.
func (r Routes) targets() []AppTarget {
	var out []AppTarget
	if r.App != nil {
		out = append(out, *r.App)
	}
	for _, m := range r.Menu {
		out = append(out, m.App)
	}
	for _, c := range r.SubCodes {
		out = append(out, c.App)
	}
	return out
}

// summary says what the routes are, for the audit log.
func (r Routes) summary() string {
	root := fmt.Sprintf("a menu of %d apps", len(r.Menu))
	if r.App != nil {
		root = "app " + r.App.App + " in " + r.App.Environment
	}
	return fmt.Sprintf("version %d, %s, %d sub-codes", r.Version, root, len(r.SubCodes))
}

// check validates the form of the routes; whether the targets exist is
// checked when they are written.
func (r Routes) check(set limits.Set) error {
	if (r.App != nil) == (len(r.Menu) > 0) {
		return plxerr.New(plxerr.InvalidFormat, "a short code opens either one app or a menu of apps")
	}
	if err := r.checkMenu(set.Get(limits.UssdHomeMenuItems)); err != nil {
		return err
	}
	seen := make(map[string]bool, len(r.SubCodes))
	for _, c := range r.SubCodes {
		if err := c.check(set.Get(limits.UssdSubCodeDepth)); err != nil {
			return err
		}
		if seen[c.Code] {
			return plxerr.New(plxerr.InvalidFormat, "the sub-code %s has two routes", c.Code)
		}
		seen[c.Code] = true
	}
	return nil
}

// checkMenu bounds the menu. An app is in it once, which also bounds the
// hidden entries.
func (r Routes) checkMenu(most int64) error {
	var visible int64
	seen := make(map[AppTarget]bool, len(r.Menu))
	for _, m := range r.Menu {
		if seen[m.App] {
			return plxerr.New(plxerr.InvalidFormat, "the menu has the same app and environment twice")
		}
		seen[m.App] = true
		if !m.Hidden {
			visible++
		}
	}
	if len(r.Menu) > 0 && visible == 0 {
		return plxerr.New(plxerr.InvalidFormat, "the menu hides every one of its entries")
	}
	if visible > most {
		return plxerr.New(plxerr.LimitExceeded, "the menu shows %d apps; ussd.homeMenuItems allows %d", visible, most)
	}
	return nil
}

// check validates the form of a sub-code. An empty code is the short code
// itself, which never opens a plugin or a page: only an app gives a session
// its identity, language and settings (USSD-013).
func (c SubCode) check(depth int64) error {
	if c.Code == "" {
		if c.Plugin != "" || c.Route != "" {
			return plxerr.New(plxerr.RouteTargetInvalid, "the short code itself opens an app or a menu, not a plugin or a page")
		}
		return plxerr.New(plxerr.InvalidFormat, "a sub-code has at least one digit")
	}
	groups := strings.Split(c.Code, "*")
	if slices.ContainsFunc(groups, func(g string) bool { return !subCodeGroup.MatchString(g) }) {
		return plxerr.New(plxerr.InvalidFormat, "a sub-code is groups of 1 to 6 digits joined by stars, such as 2*5")
	}
	if int64(len(groups)) > depth {
		return plxerr.New(plxerr.LimitExceeded, "the sub-code %s has %d levels; ussd.subCodeDepth allows %d", c.Code, len(groups), depth)
	}
	if c.Plugin != "" && c.Route != "" {
		return invalidTarget(c.Code, "names a plugin and a page; it opens one of them")
	}
	return nil
}

// invalidTarget refuses the target of a sub-code, which it names.
func invalidTarget(code, why string) error {
	return (&plxerr.Error{Code: plxerr.RouteTargetInvalid, Message: "the sub-code " + code + " " + why}).WithDetail("sub_code", code)
}

// missing returns the refusal when err says that a target does not exist, and
// err itself for any other failure.
func missing(err, refusal error) error {
	if code, ok := plxerr.CodeOf(err); ok && code == plxerr.ResourceNotFound {
		return refusal
	}
	return err
}

// writeRoutes checks every target and replaces the stored routes.
func (s *Service) writeRoutes(ctx context.Context, tx pgx.Tx, p auth.Principal, code dbgen.ShortCode, in Routes) error {
	title, err := texts("the menu title", in.MenuTitle, maxLabel)
	if err != nil {
		return err
	}
	rows, err := s.routeRows(ctx, tx, in)
	if err != nil {
		return err
	}
	q := dbgen.New(tx)
	if err := q.PutShortCodeRouteSet(ctx, dbgen.PutShortCodeRouteSetParams{
		ShortCodeID: code.ID, OrganizationID: code.OrganizationID, Version: in.Version + 1, MenuTitle: title,
		UpdatedAt: storage.Timestamp(s.now()), UpdatedBy: p.Actor().Display,
	}); err != nil {
		return fmt.Errorf("routing: store the routes: %w", err)
	}
	if err := q.DeleteShortCodeRoutes(ctx, code.ID); err != nil {
		return fmt.Errorf("routing: remove the earlier routes: %w", err)
	}
	for i, r := range rows {
		id, err := s.o.IDs.New()
		if err != nil {
			return fmt.Errorf("routing: %w", err)
		}
		r.ID, r.ShortCodeID, r.OrganizationID = storage.MustUUID(id), code.ID, code.OrganizationID
		r.Position = int32(i) //nolint:gosec // bounded by the size of a request
		if err := q.InsertShortCodeRoute(ctx, r); err != nil {
			return fmt.Errorf("routing: store a route: %w", err)
		}
	}
	return nil
}

// routeRows finds the target of every route and returns the rows to store.
func (s *Service) routeRows(ctx context.Context, tx pgx.Tx, in Routes) ([]dbgen.InsertShortCodeRouteParams, error) {
	f := &finder{tx: tx, drafts: s.o.Drafts, apps: map[AppTarget]found{}, channels: map[string]channel{}}
	var rows []dbgen.InsertShortCodeRouteParams
	add := func(kind string, app AppTarget, label []byte) error {
		t, err := f.app(ctx, app)
		if err != nil {
			return err
		}
		rows = append(rows, dbgen.InsertShortCodeRouteParams{Kind: kind, AppID: t.app, EnvironmentID: t.env, Label: label})
		return nil
	}
	none := []byte("{}")
	if in.App != nil {
		if err := add(kindRoot, *in.App, none); err != nil {
			return nil, missing(err, plxerr.New(plxerr.RouteTargetInvalid, "the short code opens an app or environment the organisation does not have"))
		}
	}
	for i, m := range in.Menu {
		label, err := texts(fmt.Sprintf("the label of menu entry %d", i+1), m.Label, maxLabel)
		if err != nil {
			return nil, err
		}
		if err := add(kindMenu, m.App, label); err != nil {
			return nil, missing(err, plxerr.New(plxerr.RouteTargetInvalid, "menu entry %d opens an app or environment the organisation does not have", i+1))
		}
		rows[len(rows)-1].Hidden = m.Hidden
	}
	for _, c := range in.SubCodes {
		if err := add(kindSub, c.App, none); err != nil {
			return nil, missing(err, invalidTarget(c.Code, "opens an app or environment the organisation does not have"))
		}
		if err := f.check(ctx, c); err != nil {
			return nil, err
		}
		last := &rows[len(rows)-1]
		last.SubCode, last.PluginKey, last.Route = c.Code, c.Plugin, c.Route
	}
	return rows, nil
}
