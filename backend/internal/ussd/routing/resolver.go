// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"crypto/subtle"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Kind is what a dial opens.
type Kind int

// The kinds of a target.
const (
	// KindApp opens an app, one of its plugins or one of its pages.
	KindApp Kind = iota + 1
	// KindMenu shows the menu of a code that several apps share (USSD-014).
	KindMenu
	// KindProof is the dial that proved the code; it opens nothing (USSD-012).
	KindProof
)

// Dial is what a gateway reports of a new session.
type Dial struct {
	// Adapter identifies the connection the dial arrived through.
	Adapter string
	// Code is the short code, such as "847".
	Code string
	// SubCode is what followed it, such as "2*5", without the final hash.
	SubCode string
}

// AppRef is an app in one environment, all by identifier.
type AppRef struct{ Organization, App, Environment string }

// MenuItem is an entry of a menu.
type MenuItem struct {
	App AppRef
	// Name is the app's name, for a language Label does not have.
	Name  string
	Label map[string]string
}

// Target is where a dial leads. Its maps and slices are shared with the
// cache; the caller must not change them.
type Target struct {
	Kind Kind
	App  AppRef
	// Plugin or Route is what the app opens; without either it opens its home
	// menu.
	Plugin string
	Route  string
	// Menu and MenuTitle are set for KindMenu.
	Menu      []MenuItem
	MenuTitle map[string]string
	// Rest is the part of the sub-code no route matched, which answers the
	// first screens as if it had been typed there.
	Rest string
}

// Settings are the settings of an app the data plane needs.
type Settings struct {
	Paused        bool
	PausedMessage map[string]string
}

// The bounds of the resolver's caches: how long a change of a route or a
// pause may take to be seen by every process, and how many codes, and apps,
// one process keeps.
const (
	cacheTTL   = 15 * time.Second
	cacheItems = 1000
)

// Resolver finds what a dial opens. It is safe for concurrent use.
type Resolver struct {
	db       *storage.DB
	audit    *audit.Log
	now      func() time.Time
	codes    *cache[dialled, *served]
	settings *cache[AppRef, Settings]
}

// dialled identifies a code as the data plane knows it.
type dialled struct{ adapter, code string }

// served is what an active code opens.
type served struct {
	// root is the target of the code itself; its Kind is zero when every app
	// it opened is gone.
	root Target
	subs map[string]Target
}

// NewResolver returns a resolver over a pool that may write. A dial that
// proves a code is written to the audit log; now is the clock, nil for
// time.Now.
func NewResolver(db *storage.DB, log *audit.Log, now func() time.Time) (*Resolver, error) {
	if db == nil || log == nil {
		return nil, errors.New("routing: the resolver needs a database and the audit log")
	}
	if now == nil {
		now = time.Now
	}
	return &Resolver{
		db: db, audit: log, now: now,
		codes: newCache[dialled, *served](cacheItems, cacheTTL, now), settings: newCache[AppRef, Settings](cacheItems, cacheTTL, now),
	}, nil
}

// Resolve returns what a dial opens (USSD-013), or records it as the proof of
// a code that waits for one (USSD-012). PLX-3200 when the code is not in
// service and PLX-3204 when no connection serves it.
func (r *Resolver) Resolve(ctx context.Context, d Dial) (Target, error) {
	key := dialled{adapter: d.Adapter, code: d.Code}
	if s, ok := r.codes.get(key); ok {
		return s.target(d.SubCode)
	}
	adapter, err := storage.UUID(d.Adapter)
	if err != nil {
		return Target{}, unavailable()
	}
	var code dbgen.ShortCode
	var s *served
	err = r.inScope(ctx, func(ctx context.Context, tx pgx.Tx) error {
		if code, err = dbgen.New(tx).GetDialledShortCode(ctx, dbgen.GetDialledShortCodeParams{Code: d.Code, AdapterID: adapter}); err != nil {
			return err //nolint:wrapcheck // told apart below
		}
		if State(code.State) == StateActive && code.AdapterID.Valid {
			s, err = readServed(ctx, tx, code)
		}
		return err
	})
	switch {
	case errors.Is(err, pgx.ErrNoRows):
		return Target{}, unavailable()
	case err != nil:
		return Target{}, fmt.Errorf("routing: find the short code: %w", err)
	case s != nil:
		r.codes.put(key, s)
		return s.target(d.SubCode)
	case State(code.State) == StateActive:
		return Target{}, plxerr.New(plxerr.ShortCodeProviderMissing, "no active connection serves the short code")
	case State(code.State) == StateUnproven && code.AdapterID.Valid:
		return r.prove(ctx, code, d.SubCode)
	}
	return Target{}, unavailable()
}

// unavailable is the refusal of a code that is not in service. It is the same
// for a code nobody has registered and for a wrong proof, so a caller learns
// neither.
func unavailable() error {
	return plxerr.New(plxerr.ShortCodeUnavailable, "the short code is not in service")
}

// readServed reads what an active code opens.
func readServed(ctx context.Context, tx pgx.Tx, code dbgen.ShortCode) (*served, error) {
	q := dbgen.New(tx)
	out := &served{subs: map[string]Target{}}
	rows, err := q.ListDialledRoutes(ctx, code.ID)
	if err != nil {
		return nil, fmt.Errorf("read the routes: %w", err)
	}
	for _, row := range rows {
		app := AppRef{Organization: storage.ID(code.OrganizationID), App: storage.ID(row.AppID), Environment: storage.ID(row.EnvironmentID)}
		switch row.Kind {
		case kindRoot:
			out.root = Target{Kind: KindApp, App: app}
		case kindMenu:
			label, err := textMap(row.Label)
			if err != nil {
				return nil, err
			}
			out.root.Kind = KindMenu
			out.root.Menu = append(out.root.Menu, MenuItem{App: app, Name: row.AppName, Label: label})
		case kindSub:
			out.subs[row.SubCode] = Target{Kind: KindApp, App: app, Plugin: row.PluginKey, Route: row.Route}
		}
	}
	if out.root.Kind != KindMenu {
		return out, nil
	}
	set, err := q.GetShortCodeRouteSet(ctx, code.ID)
	if err != nil {
		return nil, fmt.Errorf("read the menu title: %w", err)
	}
	out.root.MenuTitle, err = textMap(set.MenuTitle)
	return out, err
}

// target returns the route of the longest part of the sub-code that has one,
// and otherwise what the code itself opens. A part ends at a star, so "2" is
// a part of "2*5" and not of "25".
func (s *served) target(sub string) (Target, error) {
	for part := sub; part != ""; {
		if t, ok := s.subs[part]; ok {
			t.Rest = strings.TrimPrefix(sub[len(part):], "*")
			return t, nil
		}
		part = part[:max(strings.LastIndexByte(part, '*'), 0)]
	}
	if s.root.Kind == 0 {
		return Target{}, unavailable()
	}
	t := s.root
	t.Rest = sub
	return t, nil
}

// prove compares a dial with the number the code waits for and marks the code
// proven when they agree. A dial that is not such a number, as an ordinary
// customer's, does not use up an attempt.
func (r *Resolver) prove(ctx context.Context, code dbgen.ShortCode, number string) (Target, error) {
	if len(number) != proofDigits || strings.ContainsFunc(number, func(c rune) bool { return c < '0' || c > '9' }) {
		return Target{}, unavailable()
	}
	proven := false
	err := r.inScope(ctx, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		proven, err = r.useProof(ctx, tx, code, number)
		return err
	})
	if err != nil {
		return Target{}, fmt.Errorf("routing: prove the short code: %w", err)
	}
	if !proven {
		return Target{}, unavailable()
	}
	return Target{Kind: KindProof}, nil
}

// useProof reports whether the number is the one the code waits for, and
// stores what follows from it: the proven code, or one more wrong attempt. A
// wrong number is not an error, because its transaction must be committed.
func (r *Resolver) useProof(ctx context.Context, tx pgx.Tx, code dbgen.ShortCode, number string) (bool, error) {
	q := dbgen.New(tx)
	// The lock makes the attempts of concurrent dials count one by one.
	pending, err := q.LockShortCodeProof(ctx, code.ID)
	if errors.Is(err, pgx.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("read the proof: %w", err)
	}
	if pending.Attempts >= maxProofAttempts || !r.now().Before(pending.ExpiresAt.Time) {
		return false, nil
	}
	if got := proofHash(number); subtle.ConstantTimeCompare(got[:], pending.TokenHash) != 1 {
		if err := q.CountShortCodeProofAttempt(ctx, code.ID); err != nil {
			return false, fmt.Errorf("count the attempt: %w", err)
		}
		return false, nil
	}
	if _, err := q.ProveShortCode(ctx, dbgen.ProveShortCodeParams{ID: code.ID, Proof: string(ProofDial), ProvenAt: storage.Timestamp(r.now())}); err != nil {
		return false, fmt.Errorf("mark the code proven: %w", err)
	}
	if err := q.DeleteShortCodeProof(ctx, code.ID); err != nil {
		return false, fmt.Errorf("remove the used proof: %w", err)
	}
	// The log belongs to the organisation, which the dial did not name.
	org := storage.ID(code.OrganizationID)
	if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: org, Scope: storage.ScopeUSSD}); err != nil {
		return false, fmt.Errorf("prove the code: %w", err)
	}
	if _, err := r.audit.Append(ctx, tx, audit.Entry{
		OrganizationID: org, Actor: audit.Actor{Kind: "system", Display: "ussd role"},
		Action: audit.ShortCodeProven, TargetKind: "short_code", TargetID: storage.ID(code.ID),
		Detail: "a dial through adapter " + storage.ID(code.AdapterID),
	}); err != nil {
		return false, fmt.Errorf("prove the code: %w", err)
	}
	return true, nil
}

// Settings returns the settings of an app on the channel, the defaults when
// nobody has set them (CHN-024). The map is shared with the cache; the caller
// must not change it.
func (r *Resolver) Settings(ctx context.Context, app AppRef) (Settings, error) {
	if s, ok := r.settings.get(app); ok {
		return s, nil
	}
	appID, err := storage.UUID(app.App)
	if err != nil {
		return Settings{}, fmt.Errorf("routing: the app of the settings: %w", err)
	}
	envID, err := storage.UUID(app.Environment)
	if err != nil {
		return Settings{}, fmt.Errorf("routing: the environment of the settings: %w", err)
	}
	var out Settings
	err = r.inScope(ctx, func(ctx context.Context, tx pgx.Tx) error {
		row, err := dbgen.New(tx).GetUssdSettings(ctx, dbgen.GetUssdSettingsParams{AppID: appID, EnvironmentID: envID})
		if errors.Is(err, pgx.ErrNoRows) || (err == nil && storage.ID(row.OrganizationID) != app.Organization) {
			return nil
		}
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		out.Paused = row.Paused
		out.PausedMessage, err = textMap(row.PausedMessage)
		return err
	})
	if err != nil {
		return Settings{}, fmt.Errorf("routing: read the settings: %w", err)
	}
	r.settings.put(app, out)
	return out, nil
}

// inScope runs f across organisations, under the policies of the ussd role.
func (r *Resolver) inScope(ctx context.Context, f func(context.Context, pgx.Tx) error) error {
	return r.db.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, f) //nolint:wrapcheck // InTx wraps its own failures
}
