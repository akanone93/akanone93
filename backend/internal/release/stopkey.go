// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"crypto/ed25519"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

const (
	// stopOrderType separates an order from anything else the key signs.
	stopOrderType = "plux.stop.v1"
	// maxStopKeys is how many stop keys an environment has: one in use, its
	// successor, and the same again for a second holder.
	maxStopKeys = 4
	// maxStopOrder bounds an order before anything of it is read.
	maxStopOrder = 2048
	// stopOrderAge is how old an order may be, and stopOrderAhead how far
	// the owner's clock may be ahead.
	stopOrderAge   = 5 * time.Minute
	stopOrderAhead = time.Minute
	maxStopKeyName = 64

	stopScopeApp    = "app"
	stopScopePlugin = "plugin"
)

// StopKey is a public key whose signed orders stop an app or a plugin in
// one environment (SEC-146). It can never start anything.
type StopKey struct {
	ID        string
	Name      string
	PublicKey ed25519.PublicKey
	CreatedAt time.Time
}

func stopKeyOf(r dbgen.StopKey) StopKey {
	return StopKey{ID: storage.ID(r.ID), Name: r.Name, PublicKey: r.PublicKey, CreatedAt: storage.Time(r.CreatedAt)}
}

// RegisterStopKey adds a stop key to an environment.
func (s *Service) RegisterStopKey(ctx context.Context, p auth.Principal, appID, envID, name string, public []byte) (StopKey, error) {
	if err := authorizeSomeEnvironment(p, auth.KillswitchManage, appID); err != nil {
		return StopKey{}, err
	}
	if len(public) != ed25519.PublicKeySize || bytes.Equal(public, make([]byte, ed25519.PublicKeySize)) {
		return StopKey{}, plxerr.New(plxerr.InvalidFormat, "a stop key is an Ed25519 public key of %d bytes", ed25519.PublicKeySize)
	}
	if name == "" || len(name) > maxStopKeyName {
		return StopKey{}, plxerr.New(plxerr.InvalidFormat, "a stop key needs a name of at most %d characters", maxStopKeyName)
	}
	id, err := s.newID()
	if err != nil {
		return StopKey{}, err
	}
	var out StopKey
	err = s.inWatched(ctx, p, auth.KillswitchManage, appID, envID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, _ pgtype.UUID, env dbgen.Environment) error {
		// The environment's lock keeps two registrations from both passing the count.
		if _, err := q.LockEnvironment(ctx, env.ID); err != nil {
			return failure(err, "environment")
		}
		keys, err := q.ListStopKeys(ctx, env.ID)
		if err != nil {
			return failure(err, "stop key")
		}
		if len(keys) >= maxStopKeys {
			return plxerr.New(plxerr.LimitExceeded, "environment %s has %d stop keys already; revoke one", env.Key, maxStopKeys)
		}
		if slices.ContainsFunc(keys, func(k dbgen.StopKey) bool { return bytes.Equal(k.PublicKey, public) }) {
			return plxerr.New(plxerr.InvalidFormat, "this key is registered already")
		}
		row, err := q.InsertStopKey(ctx, dbgen.InsertStopKeyParams{
			ID: storage.MustUUID(id), OrganizationID: env.OrganizationID, EnvironmentID: env.ID, Name: name, PublicKey: public,
		})
		if err != nil {
			return failure(err, "stop key")
		}
		out = stopKeyOf(row)
		return s.record(ctx, tx, p, audit.Entry{Action: audit.StopKeyRegistered, TargetKind: "stop_key", TargetID: id, Detail: name})
	})
	return out, err
}

// ListStopKeys lists the stop keys of an environment.
func (s *Service) ListStopKeys(ctx context.Context, p auth.Principal, appID, envID string) ([]StopKey, error) {
	var out []StopKey
	err := s.inWatched(ctx, p, auth.KillswitchManage, appID, envID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries, _ pgtype.UUID, env dbgen.Environment) error {
		rows, err := q.ListStopKeys(ctx, env.ID)
		if err != nil {
			return failure(err, "stop key")
		}
		for _, r := range rows {
			out = append(out, stopKeyOf(r))
		}
		return nil
	})
	return out, err
}

// RevokeStopKey removes a stop key; what it stopped stays stopped.
func (s *Service) RevokeStopKey(ctx context.Context, p auth.Principal, appID, envID, id string) error {
	if err := authorizeSomeEnvironment(p, auth.KillswitchManage, appID); err != nil {
		return err
	}
	key, err := storage.UUID(id)
	if err != nil {
		return plxerr.New(plxerr.ResourceNotFound, "no such stop key")
	}
	return s.inWatched(ctx, p, auth.KillswitchManage, appID, envID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, _ pgtype.UUID, env dbgen.Environment) error {
		n, err := q.DeleteStopKey(ctx, dbgen.DeleteStopKeyParams{ID: key, EnvironmentID: env.ID})
		if err != nil {
			return failure(err, "stop key")
		}
		if n == 0 {
			return plxerr.New(plxerr.ResourceNotFound, "no such stop key")
		}
		return s.record(ctx, tx, p, audit.Entry{Action: audit.StopKeyRevoked, TargetKind: "stop_key", TargetID: id})
	})
}

// stopOrder is what a stop key signs.
type stopOrder struct {
	Type         string `json:"type"`
	Organization string `json:"organization"`
	App          string `json:"app"`
	Environment  string `json:"environment"`
	Key          string `json:"key"`
	Scope        string `json:"scope"`
	Target       string `json:"target"`
	IssuedAt     string `json:"issued_at"`
}

// readStopOrder reads an order in its one canonical form.
func readStopOrder(raw []byte, now time.Time) (stopOrder, time.Time, error) {
	bad := func(why string) (stopOrder, time.Time, error) {
		return stopOrder{}, time.Time{}, plxerr.New(plxerr.InvalidFormat, "the stop order %s", why)
	}
	if len(raw) > maxStopOrder {
		return bad("is too long")
	}
	var o stopOrder
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&o); err != nil || o.Type != stopOrderType {
		return bad("is not a " + stopOrderType)
	}
	canonical, err := jcs.Marshal(map[string]any{
		"type": o.Type, "organization": o.Organization, "app": o.App, "environment": o.Environment,
		"key": o.Key, "scope": o.Scope, "target": o.Target, "issued_at": o.IssuedAt,
	})
	if err != nil || !bytes.Equal(canonical, raw) {
		return bad("is not canonical JSON")
	}
	if (o.Scope != stopScopeApp || o.Target != "") && (o.Scope != stopScopePlugin || !schema.ValidKey(o.Target)) {
		return bad("names neither the app nor a plugin")
	}
	at, err := time.Parse(time.RFC3339Nano, o.IssuedAt)
	if err != nil || at.Before(now.Add(-stopOrderAge)) || at.After(now.Add(stopOrderAhead)) {
		return bad("is too old or from the future")
	}
	return o, at.Truncate(time.Microsecond), nil // as the database keeps it
}

// errStopRefused is the one answer to an order whose key, place or
// signature is wrong: it tells a stranger nothing about what exists.
func errStopRefused() error {
	return plxerr.New(plxerr.PermissionDenied, "no stop key of this environment signed the order")
}

// SubmitStopOrder carries out an order signed with a stop key: it switches
// the app or one plugin off on every channel of the environment (SEC-146).
// It takes no principal, because the signature is the authority, and no
// change freeze or approval holds it. It returns the channels.
func (s *Service) SubmitStopOrder(ctx context.Context, raw, signature []byte) ([]string, error) {
	o, at, err := readStopOrder(raw, s.now())
	if err != nil {
		return nil, err
	}
	key, err1 := storage.UUID(o.Key)
	_, err2 := storage.UUID(o.Organization)
	if err := errors.Join(err1, err2); err != nil {
		return nil, errStopRefused()
	}
	p := auth.Principal{
		Identity:       auth.Identity{Kind: auth.KindSystem, ID: "stop-key:" + o.Key, Display: "Stop key"},
		OrganizationID: o.Organization,
	}
	var channels []string
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		app, env, err := s.environment(ctx, q, o.App, o.Environment)
		if err != nil {
			return hidden(err)
		}
		k, err := q.GetStopKeyForUpdate(ctx, dbgen.GetStopKeyForUpdateParams{ID: key, EnvironmentID: env.ID})
		if err != nil {
			return hidden(failure(err, "stop key"))
		}
		if len(k.PublicKey) != ed25519.PublicKeySize || !ed25519.Verify(k.PublicKey, raw, signature) {
			return errStopRefused()
		}
		if k.LastOrderAt.Valid && !at.After(storage.Time(k.LastOrderAt)) {
			return plxerr.New(plxerr.PreconditionFailed, "an order of this key as new as this one was carried out already")
		}
		if err := q.SetStopKeyLastOrder(ctx, dbgen.SetStopKeyLastOrderParams{ID: k.ID, LastOrderAt: storage.Timestamp(at)}); err != nil {
			return failure(err, "stop key")
		}
		p.Display = "Stop key " + k.Name
		channels, err = s.stopEverywhere(ctx, tx, p, app, env, o)
		return err
	})
	return channels, err
}

// hidden turns "there is no such thing" into the refusal of a stranger.
func hidden(err error) error {
	if code, ok := plxerr.CodeOf(err); ok && code == plxerr.ResourceNotFound {
		return errStopRefused()
	}
	return err
}

// stopEverywhere applies an order to every channel of an environment.
func (s *Service) stopEverywhere(ctx context.Context, tx pgx.Tx, p auth.Principal, app pgtype.UUID, env dbgen.Environment, o stopOrder) ([]string, error) {
	q := dbgen.New(tx)
	list, err := q.ListChannelsOfEnvironment(ctx, env.ID)
	if err != nil {
		return nil, failure(err, "channel")
	}
	var channels []string
	for _, c := range list {
		ch, err := q.GetChannelForUpdate(ctx, dbgen.GetChannelForUpdateParams{EnvironmentID: env.ID, Key: c.Key})
		if err != nil {
			return nil, failure(err, "channel")
		}
		t := controlTarget{app: app, env: env, ch: ch}
		if o.Scope == stopScopeApp {
			err = s.stopApp(ctx, tx, p, t)
		} else {
			err = s.stopPlugin(ctx, tx, p, t, o.Target)
		}
		if err != nil {
			return nil, err
		}
		channels = append(channels, ch.Key)
	}
	return channels, nil
}

func (s *Service) stopPlugin(ctx context.Context, tx pgx.Tx, p auth.Principal, t controlTarget, plugin string) error {
	k := controldoc.KillSwitch{Scope: controldoc.ScopePlugin, Target: plugin}
	return s.writeControl(ctx, tx, p, t, controlChange{
		detail: fmt.Sprintf("kill switch %s %s on, by a signed stop order", k.Scope, k.Target),
		apply: func(_ context.Context, _ *dbgen.Queries, _ controlTarget, c *controlContent) error {
			if !slices.Contains(c.Switches, k) {
				c.Switches = append(c.Switches, k)
			}
			return nil
		},
	})
}

// stopApp sets the app's own switch, which every manifest carries, and
// leaves the channel's other switches as they are.
func (s *Service) stopApp(ctx context.Context, tx pgx.Tx, p auth.Principal, t controlTarget) error {
	q := dbgen.New(tx)
	row, err := s.controlRow(ctx, q, t.ch)
	if err != nil || row.AppKillSwitch {
		return err
	}
	by := p.Actor()
	if _, err := q.UpsertChannelControl(ctx, dbgen.UpsertChannelControlParams{
		ChannelID: t.ch.ID, OrganizationID: t.ch.OrganizationID, KillSwitchPlugins: row.KillSwitchPlugins,
		AppKillSwitch: true, MandatoryUpdate: row.MandatoryUpdate, Message: row.Message,
		UpdatedByKind: by.Kind, UpdatedByID: by.ID, UpdatedBy: by.Display,
	}); err != nil {
		return failure(err, "control")
	}
	if err := s.enqueueManifest(ctx, tx, t.ch); err != nil {
		return err
	}
	return s.record(ctx, tx, p, audit.Entry{
		Action: audit.ControlChanged, TargetKind: "channel", TargetID: storage.ID(t.ch.ID),
		Detail: "app kill switch on, by a signed stop order",
	})
}
