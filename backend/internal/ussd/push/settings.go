// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// maxName is the longest registered name. It stands on every pushed screen,
// and one in Amharic has 70 characters in all (3GPP TS 23.038).
const maxName = 30

// Settings are what an app may push in one environment.
type Settings struct {
	// App is an identifier and Environment the key of an environment.
	App, Environment string
	// Confirmation lets the app confirm what a person has just started.
	Confirmation bool
	// ServerPrompt lets the app's own servers start a session.
	ServerPrompt bool
	// PINInPush lets either of them ask for the PIN.
	PINInPush bool
	// RegisteredName is what every pushed screen begins with.
	RegisteredName string
	QuietHours     QuietHours
	// Version counts the changes; zero is an app nobody has set anything for.
	Version   int64
	UpdatedAt time.Time
}

// Changed is the result of a change of the settings.
type Changed struct {
	// Settings are those in force: the old ones while the change waits.
	Settings Settings
	// PendingApproval names the approval the change waits for, or is "" when
	// it took effect. The same call does it once the approval is given.
	PendingApproval string
}

// GetSettings returns the settings of an app in an environment, with every
// use off when nobody has set any. It needs ussd.view.
func (s *Service) GetSettings(ctx context.Context, p auth.Principal, app, environment string) (Settings, error) {
	if err := p.AuthorizeEnvironment(auth.USSDView, app, environment); err != nil {
		return Settings{}, fmt.Errorf("push: %w", err)
	}
	var out Settings
	err := s.inOrg(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		env, err := find(ctx, tx, app, environment)
		if err != nil {
			return err
		}
		out, err = readSettings(ctx, tx, env)
		return err
	})
	return out, err
}

// SetSettings replaces the settings. in.Version is the version it replaces,
// zero for the first; PLX-1030 when they changed since. Switching a use on
// waits for somebody else's approval, and so does another name or other quiet
// hours while a use stays on, because both are part of what was approved.
// Switching off waits for nobody. It needs ussd.push.manage, and with it a
// fresh step-up.
func (s *Service) SetSettings(ctx context.Context, p auth.Principal, in Settings) (Changed, error) {
	if err := p.AuthorizeEnvironment(auth.USSDPushManage, in.App, in.Environment); err != nil {
		return Changed{}, fmt.Errorf("push: %w", err)
	}
	hours, err := in.check()
	if err != nil {
		return Changed{}, err
	}
	var out Changed
	err = s.inOrg(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		env, err := find(ctx, tx, in.App, in.Environment)
		if err != nil {
			return err
		}
		if out.Settings, err = readSettings(ctx, tx, env); err != nil {
			return err
		}
		if out.Settings.Version != in.Version {
			return changedSince(in.Version)
		}
		if in.opens(out.Settings) {
			if err := s.approve(ctx, tx, p, env, in); err != nil {
				return err
			}
		}
		if out.Settings, err = s.write(ctx, tx, p, env, in, hours); err != nil {
			return err
		}
		return s.audit(ctx, tx, audit.Entry{
			OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: audit.USSDPushSettingsSet, TargetKind: targetApp, TargetID: in.App,
			Detail: fmt.Sprintf("%s: version %d, %s", in.Environment, out.Settings.Version, in.describe()),
		})
	})
	if request, ok := pending(err); ok {
		out.PendingApproval = request
		return out, nil
	}
	if err != nil {
		return Changed{}, err
	}
	return out, nil
}

func changedSince(version int64) error {
	return plxerr.New(plxerr.RevisionConflict, "the settings are not at version %d; read them again", version)
}

// check checks the form of the settings and returns their quiet hours. The
// name and the hours are required also while every use is off, so that no use
// can be switched on without them.
func (in Settings) check() (quiet, error) {
	name := in.RegisteredName
	if strings.TrimSpace(name) != name || name == "" || !utf8.ValidString(name) || utf8.RuneCountInString(name) > maxName ||
		strings.IndexFunc(name, unicode.IsControl) >= 0 {
		return quiet{}, invalid("the registered name has 1 to %d characters, with no control character and no space around it", maxName)
	}
	return in.QuietHours.read()
}

// opens reports whether a change lets the app do more than was approved.
func (in Settings) opens(have Settings) bool {
	if in.Confirmation && !have.Confirmation || in.ServerPrompt && !have.ServerPrompt || in.PINInPush && !have.PINInPush {
		return true
	}
	on := in.Confirmation || in.ServerPrompt || in.PINInPush
	return on && (in.RegisteredName != have.RegisteredName || in.QuietHours != have.QuietHours)
}

// describe is what the approvers and the audit log see in one line.
func (in Settings) describe() string {
	state := func(on bool) string {
		if on {
			return "on"
		}
		return "off"
	}
	return fmt.Sprintf("confirmation %s, server prompt %s, PIN %s, name %q, quiet from %s to %s in %s",
		state(in.Confirmation), state(in.ServerPrompt), state(in.PINInPush), in.RegisteredName,
		in.QuietHours.Start, in.QuietHours.End, in.QuietHours.TimeZone)
}

// approve asks the approval engine about settings that open something. The
// approval is bound to the version they replace and to all they say.
func (s *Service) approve(ctx context.Context, tx pgx.Tx, p auth.Principal, env dbgen.Environment, in Settings) error {
	if s.o.Approvals == nil {
		return unavailable("this server has no approval engine, so no use of push can be switched on")
	}
	id := storage.ID(env.ID)
	content := struct {
		Environment    string     `json:"environment"`
		EnvironmentID  string     `json:"environmentId"`
		Replaces       int64      `json:"replaces"`
		Confirmation   bool       `json:"confirmation"`
		ServerPrompt   bool       `json:"serverPrompt"`
		PINInPush      bool       `json:"pinInPush"`
		RegisteredName string     `json:"registeredName"`
		QuietHours     QuietHours `json:"quietHours"`
	}{env.Key, id, in.Version, in.Confirmation, in.ServerPrompt, in.PINInPush, in.RegisteredName, in.QuietHours}
	hash, err := approval.HashJSON(content)
	if err != nil {
		return fmt.Errorf("push: %w", err)
	}
	payload, err := json.Marshal(content)
	if err != nil {
		return fmt.Errorf("push: %w", err)
	}
	return approval.Require(ctx, s.o.Approvals, tx, approval.Artifact{ //nolint:wrapcheck // a refusal for the caller
		Resource: schema.PolicyResourceSecurityConfiguration, OrganizationID: p.OrganizationID, AppID: in.App,
		Environment: approval.Environment{ID: id, Key: env.Key, Production: env.Production},
		Action:      approval.ActionUSSDPush, Subject: "ussdPush:" + id, Hash: hash,
		Summary: "USSD push in " + env.Key + ": " + in.describe(),
		Payload: payload, Requester: p.Actor(), RequesterUser: p.UserID,
	})
}

// pending returns the approval a refusal of the engine asks for.
func pending(err error) (string, bool) {
	var refusal *plxerr.Error
	if !errors.As(err, &refusal) {
		return "", false
	}
	switch refusal.Code {
	case plxerr.ApprovalRequired, plxerr.ApprovalInvalidated, plxerr.ApprovalExpired:
		request := refusal.Details["request"]
		return request, request != ""
	}
	return "", false
}

// write stores the settings when the version is still the one the caller
// read.
func (s *Service) write(ctx context.Context, tx pgx.Tx, p auth.Principal, env dbgen.Environment, in Settings, hours quiet) (Settings, error) {
	q, now, by := dbgen.New(tx), storage.Timestamp(s.now()), p.Actor().Display
	start, end := int32(hours.start), int32(hours.end) //nolint:gosec // minutes of a day
	var row dbgen.UssdPushSetting
	var err error
	if in.Version == 0 {
		row, err = q.InsertUssdPushSettings(ctx, dbgen.InsertUssdPushSettingsParams{
			AppID: env.AppID, EnvironmentID: env.ID, OrganizationID: storage.MustUUID(p.OrganizationID),
			Confirmation: in.Confirmation, ServerPrompt: in.ServerPrompt, PinInPush: in.PINInPush, RegisteredName: in.RegisteredName,
			QuietStart: start, QuietEnd: end, TimeZone: in.QuietHours.TimeZone, UpdatedAt: now, UpdatedBy: by,
		})
	} else {
		row, err = q.UpdateUssdPushSettings(ctx, dbgen.UpdateUssdPushSettingsParams{
			AppID: env.AppID, EnvironmentID: env.ID,
			Confirmation: in.Confirmation, ServerPrompt: in.ServerPrompt, PinInPush: in.PINInPush, RegisteredName: in.RegisteredName,
			QuietStart: start, QuietEnd: end, TimeZone: in.QuietHours.TimeZone, UpdatedAt: now, UpdatedBy: by, ExpectedVersion: in.Version,
		})
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return Settings{}, changedSince(in.Version)
	}
	if err != nil {
		return Settings{}, fmt.Errorf("push: store the settings: %w", err)
	}
	return settingsOf(row, env.Key), nil
}

// readSettings reads the settings of an environment.
func readSettings(ctx context.Context, tx pgx.Tx, env dbgen.Environment) (Settings, error) {
	row, err := dbgen.New(tx).GetUssdPushSettings(ctx, dbgen.GetUssdPushSettingsParams{AppID: env.AppID, EnvironmentID: env.ID})
	if errors.Is(err, pgx.ErrNoRows) {
		return Settings{App: storage.ID(env.AppID), Environment: env.Key}, nil
	}
	if err != nil {
		return Settings{}, fmt.Errorf("push: read the settings: %w", err)
	}
	return settingsOf(row, env.Key), nil
}

func settingsOf(r dbgen.UssdPushSetting, environment string) Settings {
	return Settings{
		App: storage.ID(r.AppID), Environment: environment,
		Confirmation: r.Confirmation, ServerPrompt: r.ServerPrompt, PINInPush: r.PinInPush, RegisteredName: r.RegisteredName,
		QuietHours: QuietHours{Start: clockOf(r.QuietStart), End: clockOf(r.QuietEnd), TimeZone: r.TimeZone},
		Version:    r.Version, UpdatedAt: storage.Time(r.UpdatedAt),
	}
}
