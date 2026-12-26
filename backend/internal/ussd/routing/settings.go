// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// AppSettings are an app's settings on the channel in one environment, as a
// person reads and writes them.
type AppSettings struct {
	App AppTarget
	// Version counts the changes; zero is an app nobody has set anything for.
	Version int64
	// Paused ends the app's sessions on the channel (CHN-024).
	Paused bool
	// PausedMessage is the text by language; an absent language has the
	// channel's own.
	PausedMessage map[string]string
	UpdatedAt     time.Time
}

// GetSettings returns the settings of an app in an environment, the defaults
// when nobody has set them. It needs ussd.view.
func (s *Service) GetSettings(ctx context.Context, p auth.Principal, app AppTarget) (AppSettings, error) {
	if err := p.AuthorizeEnvironment(auth.USSDView, app.App, app.Environment); err != nil {
		return AppSettings{}, fmt.Errorf("routing: %w", err)
	}
	out := AppSettings{App: app}
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		appID, envID, err := environment(ctx, tx, app)
		if err != nil {
			return err
		}
		row, err := dbgen.New(tx).GetUssdSettings(ctx, dbgen.GetUssdSettingsParams{AppID: appID, EnvironmentID: envID})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return fmt.Errorf("routing: read the settings: %w", err)
		}
		out, err = appSettings(app, row)
		return err
	})
	return out, err
}

// SetSettings replaces the settings. in.Version is the version it replaces,
// zero for the first; PLX-1030 when they changed since. It needs ussd.manage
// (CHN-024).
func (s *Service) SetSettings(ctx context.Context, p auth.Principal, in AppSettings) (AppSettings, error) {
	if err := p.AuthorizeEnvironment(auth.USSDManage, in.App.App, in.App.Environment); err != nil {
		return AppSettings{}, fmt.Errorf("routing: %w", err)
	}
	var out AppSettings
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		set, err := s.limits(ctx, tx, p.OrganizationID)
		if err != nil {
			return err
		}
		// The message is a screen of its own, so it is at most one.
		message, err := texts("the paused message", in.PausedMessage, set.Get(limits.UssdScreenCharsGsm))
		if err != nil {
			return err
		}
		appID, envID, err := environment(ctx, tx, in.App)
		if err != nil {
			return err
		}
		row, err := s.writeSettings(ctx, tx, p, appID, envID, in, message)
		if err != nil {
			return err
		}
		if out, err = appSettings(in.App, row); err != nil {
			return err
		}
		state := "in service"
		if out.Paused {
			state = "paused"
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.USSDSettingsSet, "app", in.App.App,
			fmt.Sprintf("%s: version %d, %s", in.App.Environment, out.Version, state))
	})
	return out, err
}

// writeSettings stores the settings when the version is still the one the
// caller read.
func (s *Service) writeSettings(ctx context.Context, tx pgx.Tx, p auth.Principal, appID, envID pgtype.UUID, in AppSettings, message []byte) (dbgen.UssdSetting, error) {
	q, now, by := dbgen.New(tx), storage.Timestamp(s.now()), p.Actor().Display
	var row dbgen.UssdSetting
	var err error
	if in.Version == 0 {
		row, err = q.InsertUssdSettings(ctx, dbgen.InsertUssdSettingsParams{
			AppID: appID, EnvironmentID: envID, OrganizationID: storage.MustUUID(p.OrganizationID),
			Paused: in.Paused, PausedMessage: message, UpdatedAt: now, UpdatedBy: by,
		})
	} else {
		row, err = q.UpdateUssdSettings(ctx, dbgen.UpdateUssdSettingsParams{
			AppID: appID, EnvironmentID: envID, Paused: in.Paused, PausedMessage: message,
			UpdatedAt: now, UpdatedBy: by, ExpectedVersion: in.Version,
		})
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return row, plxerr.New(plxerr.RevisionConflict, "the settings are not at version %d; read them again", in.Version)
	}
	if err != nil {
		return row, fmt.Errorf("routing: store the settings: %w", err)
	}
	return row, nil
}

// appSettings converts a row.
func appSettings(app AppTarget, r dbgen.UssdSetting) (AppSettings, error) {
	message, err := textMap(r.PausedMessage)
	if err != nil {
		return AppSettings{}, err
	}
	return AppSettings{App: app, Version: r.Version, Paused: r.Paused, PausedMessage: message, UpdatedAt: r.UpdatedAt.Time}, nil
}

// environment finds an app of the organisation and its environment. An app
// in the trash, of another organisation or barred to the caller is not found.
func environment(ctx context.Context, tx pgx.Tx, t AppTarget) (app, env pgtype.UUID, err error) {
	notFound := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	app, err = storage.UUID(t.App)
	if err != nil {
		return app, env, notFound
	}
	q := dbgen.New(tx)
	if _, err = q.GetApp(ctx, app); err == nil {
		var row dbgen.Environment
		row, err = q.GetEnvironmentByKey(ctx, dbgen.GetEnvironmentByKeyParams{AppID: app, Key: t.Environment})
		env = row.ID
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return app, env, notFound
	}
	if err != nil {
		return app, env, fmt.Errorf("routing: find the environment: %w", err)
	}
	return app, env, nil
}
