// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

var (
	// senderForm is what operators accept as a sender: a number, or a name of
	// at most eleven characters (3GPP TS 23.040, 9.1.2.5).
	senderForm = regexp.MustCompile(`^(\+?[0-9]{3,15}|[A-Za-z0-9][A-Za-z0-9 ._&-]{0,10})$`)
	// templateForm is a switched-off template: the key of a plugin and of its
	// template.
	templateForm = regexp.MustCompile(`^[a-z][a-z0-9-]{0,62}/[a-z][a-z0-9-]{0,62}$`)
)

func errSender() error {
	return invalid("the sender is neither a number nor a name of at most 11 characters")
}

// Settings are how an app sends messages in one environment.
type Settings struct {
	// App and Environment are identifiers.
	App, Environment string
	// Adapter is the connection that sends; empty means that none does.
	Adapter string
	// Sender is the name or number shown as the sender.
	Sender string
	// DisabledTemplates are switched off, each as "plugin/template".
	DisabledTemplates []string
	// FromDevices lets the app on a phone send templates too (CHN-027).
	FromDevices bool
	// Version counts the changes; zero is an app nobody has set anything for.
	Version   int64
	UpdatedAt time.Time
}

// GetSettings returns the settings of an app in an environment, those of an
// app that sends nothing when nobody has set any. It needs ussd.view.
func (s *Service) GetSettings(ctx context.Context, p auth.Principal, app, environment string) (Settings, error) {
	out := Settings{App: app, Environment: environment}
	err := s.inEnvironment(ctx, p, auth.USSDView, app, environment, func(ctx context.Context, tx pgx.Tx, e place) error {
		row, err := dbgen.New(tx).GetSmsSettings(ctx, dbgen.GetSmsSettingsParams{AppID: e.app, EnvironmentID: e.environment})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return fmt.Errorf("messaging: read the settings: %w", err)
		}
		out = settingsOf(row)
		return nil
	})
	return out, err
}

// UpdateSettings replaces the settings. in.Version is the version it
// replaces, zero for the first; PLX-1030 when they changed since. It needs
// sms.templates.manage.
func (s *Service) UpdateSettings(ctx context.Context, p auth.Principal, in Settings) (Settings, error) {
	var out Settings
	err := s.inEnvironment(ctx, p, auth.SMSTemplatesManage, in.App, in.Environment, func(ctx context.Context, tx pgx.Tx, e place) error {
		if in.Sender != "" && !senderForm.MatchString(in.Sender) {
			return errSender()
		}
		off, err := s.disabled(ctx, tx, Scope{Organization: p.OrganizationID, App: in.App, Environment: in.Environment}, in.DisabledTemplates)
		if err != nil {
			return err
		}
		connection, err := connectionFor(ctx, tx, in.Adapter)
		if err != nil {
			return err
		}
		row, err := s.writeSettings(ctx, tx, p, e, in, connection, off)
		if err != nil {
			return err
		}
		out = settingsOf(row)
		uses := "no connection"
		if out.Adapter != "" {
			uses = "connection " + out.Adapter
		}
		phones := "not from phones"
		if out.FromDevices {
			phones = "also from phones"
		}
		return s.audit(ctx, tx, audit.Entry{
			OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: audit.SMSSettingsSet, TargetKind: targetApp, TargetID: in.App,
			Detail: fmt.Sprintf("%s: version %d, %s, %s, %d templates off", e.key, out.Version, uses, phones, len(off)),
		})
	})
	return out, err
}

// writeSettings stores the settings when the version is still the one the
// caller read.
func (s *Service) writeSettings(ctx context.Context, tx pgx.Tx, p auth.Principal, e place, in Settings, connection pgtype.UUID, off []string) (dbgen.SmsSetting, error) {
	q, now, by := dbgen.New(tx), storage.Timestamp(s.now()), p.Actor().Display
	var row dbgen.SmsSetting
	var err error
	if in.Version == 0 {
		row, err = q.InsertSmsSettings(ctx, dbgen.InsertSmsSettingsParams{
			AppID: e.app, EnvironmentID: e.environment, OrganizationID: storage.MustUUID(p.OrganizationID),
			AdapterID: connection, Sender: in.Sender, DisabledTemplates: off, UpdatedAt: now, UpdatedBy: by,
			FromDevices: in.FromDevices,
		})
	} else {
		row, err = q.UpdateSmsSettings(ctx, dbgen.UpdateSmsSettingsParams{
			AppID: e.app, EnvironmentID: e.environment, AdapterID: connection, Sender: in.Sender, DisabledTemplates: off,
			UpdatedAt: now, UpdatedBy: by, FromDevices: in.FromDevices, ExpectedVersion: in.Version,
		})
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return row, plxerr.New(plxerr.RevisionConflict, "the settings are not at version %d; read them again", in.Version) //nolint:wrapcheck // a new Plux error
	}
	if err != nil {
		return row, fmt.Errorf("messaging: store the settings: %w", err)
	}
	return row, nil
}

// disabled checks the switched-off templates and returns them sorted. One
// that no release declares is allowed: it may come back with a later one.
func (s *Service) disabled(ctx context.Context, tx pgx.Tx, scope Scope, names []string) ([]string, error) {
	set, err := s.o.Limits(ctx, tx, scope)
	if err != nil {
		return nil, fmt.Errorf("messaging: read the limits: %w", err)
	}
	if most := set.Get(limits.SmsTemplatesPerPlugin) * set.Get(limits.AppPlugins); int64(len(names)) > most {
		return nil, plxerr.New(plxerr.LimitExceeded, "an app has at most %d templates (%s for each of %s)", most, limits.SmsTemplatesPerPlugin, limits.AppPlugins) //nolint:wrapcheck // a new Plux error
	}
	out := make([]string, 0, len(names))
	for _, n := range names {
		if !templateForm.MatchString(n) {
			return nil, invalid(`a switched-off template is not of the form "plugin/template"`)
		}
		out = append(out, n)
	}
	slices.Sort(out)
	return slices.Compact(out), nil
}

// connectionFor finds the connection that is to send, which must be able to.
func connectionFor(ctx context.Context, tx pgx.Tx, id string) (pgtype.UUID, error) {
	if id == "" {
		return pgtype.UUID{}, nil
	}
	missing := plxerr.New(plxerr.ResourceNotFound, "no such USSD connection")
	uid, err := storage.UUID(id)
	if err != nil {
		return uid, missing //nolint:wrapcheck // a new Plux error
	}
	row, err := dbgen.New(tx).GetUssdAdapter(ctx, uid)
	if errors.Is(err, pgx.ErrNoRows) {
		return uid, missing //nolint:wrapcheck // a new Plux error
	}
	if err != nil {
		return uid, fmt.Errorf("messaging: read the connection: %w", err)
	}
	p, err := profile.Lookup(row.Profile)
	if err != nil {
		return uid, fmt.Errorf("messaging: the profile of the connection: %w", err)
	}
	if !slices.Contains(p.Capabilities, "sms") {
		return uid, adapter.Missing("sms") //nolint:wrapcheck // a Plux error
	}
	return uid, nil
}

// FromDevices refuses the messages of phones in an environment that has not
// switched them on (CHN-027). The token exchange asks before it issues a token,
// and SendFromDevice again, because a token may be older than the change.
func (s *Service) FromDevices(ctx context.Context, scope Scope) error {
	var row dbgen.SmsSetting
	err := s.inOrg(ctx, storage.Tenant{OrganizationID: scope.Organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		row, err = dbgen.New(tx).GetSmsSettings(ctx, dbgen.GetSmsSettingsParams{
			AppID: storage.MustUUID(scope.App), EnvironmentID: storage.MustUUID(scope.Environment),
		})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return fmt.Errorf("messaging: read the settings: %w", err)
	}
	if !row.FromDevices {
		return refused("the app sends no messages from phones in this environment")
	}
	return nil
}

func settingsOf(r dbgen.SmsSetting) Settings {
	out := Settings{
		App: storage.ID(r.AppID), Environment: storage.ID(r.EnvironmentID), Sender: r.Sender,
		DisabledTemplates: r.DisabledTemplates, FromDevices: r.FromDevices, Version: r.Version, UpdatedAt: storage.Time(r.UpdatedAt),
	}
	if r.AdapterID.Valid {
		out.Adapter = storage.ID(r.AdapterID)
	}
	return out
}

// place is an environment a principal was allowed to reach.
type place struct {
	app, environment pgtype.UUID
	key              string
}

// inEnvironment runs f for an environment of an app when the principal holds
// the permission there. An app in the trash, of another organisation or
// barred to the caller is not found.
func (s *Service) inEnvironment(ctx context.Context, p auth.Principal, want auth.Permission, app, environment string, f func(context.Context, pgx.Tx, place) error) error {
	// The permission is on an environment by its key, which the identifier
	// leads to only for somebody who may know the app.
	if err := p.AuthorizeSomeEnvironment(want, app); err != nil {
		return fmt.Errorf("messaging: %w", err)
	}
	return s.inOrg(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		e, err := findPlace(ctx, tx, app, environment)
		if err != nil {
			return err
		}
		if err := p.AuthorizeEnvironment(want, app, e.key); err != nil {
			return fmt.Errorf("messaging: %w", err)
		}
		return f(ctx, tx, e)
	})
}

// findPlace finds an app of the organisation and its environment.
func findPlace(ctx context.Context, tx pgx.Tx, app, environment string) (place, error) {
	missing := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	var out place
	var err error
	if out.app, err = storage.UUID(app); err != nil {
		return place{}, missing //nolint:wrapcheck // a new Plux error
	}
	if out.environment, err = storage.UUID(environment); err != nil {
		return place{}, missing //nolint:wrapcheck // a new Plux error
	}
	q := dbgen.New(tx)
	if _, err = q.GetApp(ctx, out.app); err == nil {
		var row dbgen.Environment
		row, err = q.GetEnvironment(ctx, out.environment)
		if err == nil && row.AppID != out.app {
			err = pgx.ErrNoRows
		}
		out.key = row.Key
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return place{}, missing //nolint:wrapcheck // a new Plux error
	}
	if err != nil {
		return place{}, fmt.Errorf("messaging: find the environment: %w", err)
	}
	return out, nil
}
