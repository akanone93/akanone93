// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package rollout

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Plan is the rollout plan of a release request (STU-100): how the release
// it makes reaches the devices of its channel.
type Plan struct {
	Stages         []Stage
	StartAt, EndAt time.Time
	Health         Gate
}

// planDocument is a plan as Studio stores it. Its fields are named as those
// of CreateRolloutRequest are.
type planDocument struct {
	Stages  []Stage   `json:"stages"`
	StartAt time.Time `json:"startAt"`
	EndAt   time.Time `json:"endAt"`
	Health  struct {
		MinSample                    int64        `json:"minSample"`
		WindowSeconds                int64        `json:"windowSeconds"`
		MaxCrashFreeDrop             int          `json:"maxCrashFreeDropBasisPoints"`
		MaxErrorRateIncrease         int          `json:"maxErrorRateIncreaseBasisPoints"`
		MaxActionErrorRateIncrease   int          `json:"maxActionErrorRateIncreaseBasisPoints"`
		MaxFunctionErrorRateIncrease int          `json:"maxFunctionErrorRateIncreaseBasisPoints"`
		Custom                       []CustomGate `json:"custom"`
		Action                       string       `json:"action"`
	} `json:"health"`
}

// ParsePlan reads a plan from its JSON object. A field it does not know is
// refused, so that nothing a person planned is dropped unsaid.
func ParsePlan(raw []byte) (Plan, error) {
	var doc *planDocument
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&doc); err != nil || doc == nil || dec.More() {
		return Plan{}, plxerr.New(plxerr.InvalidJSON, "the rollout plan must be a JSON object with stages, startAt, endAt and health")
	}
	h := doc.Health
	p := Plan{Stages: doc.Stages, StartAt: doc.StartAt, EndAt: doc.EndAt, Health: Gate{
		MinSample: h.MinSample, WindowSeconds: h.WindowSeconds, MaxCrashFreeDrop: h.MaxCrashFreeDrop, MaxErrorRateIncrease: h.MaxErrorRateIncrease,
		MaxActionErrorRateIncrease: h.MaxActionErrorRateIncrease, MaxFunctionErrorRateIncrease: h.MaxFunctionErrorRateIncrease, Custom: h.Custom,
	}}
	switch h.Action {
	case "", "HEALTH_ACTION_UNSPECIFIED", "HEALTH_ACTION_PAUSE":
		p.Health.Action = ActionPause
	case "HEALTH_ACTION_ROLLBACK":
		p.Health.Action = ActionRollback
	default:
		return Plan{}, plxerr.New(plxerr.InvalidEnumValue, "the rollout plan has no health action %q", h.Action)
	}
	return p, nil
}

// AtOnce reports whether the plan gives the release to every device at once
// and for good, which is a promotion and needs no rollout. A plan without
// stages is one.
func (p Plan) AtOnce() bool {
	if !p.StartAt.IsZero() || !p.EndAt.IsZero() {
		return false
	}
	return len(p.Stages) == 0 || len(p.Stages) == 1 && p.Stages[0] == Stage{BasisPoints: Buckets}
}

// Input is the rollout the plan describes, for a release still to be named.
func (p Plan) Input(appID, environmentID, channel string) CreateInput {
	return CreateInput{AppID: appID, EnvironmentID: environmentID, Channel: channel, Stages: p.Stages, StartAt: p.StartAt, EndAt: p.EndAt, Health: p.Health}
}

// Check says why Create would refuse a rollout on the channel as it stands,
// before there is a release to roll out: a plan is checked while it can still
// be changed. It reads nothing the caller must hold a permission for beyond
// the app's, which the release request asked for.
func (s *Service) Check(ctx context.Context, p auth.Principal, in CreateInput) error {
	sp, err := s.specify(in)
	if err != nil {
		return err
	}
	env, err := storage.UUID(in.EnvironmentID)
	if err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the environment identifier is not valid")
	}
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // a domain error
		q := dbgen.New(tx)
		ch, err := q.GetChannel(ctx, dbgen.GetChannelParams{EnvironmentID: env, Key: sp.channel})
		if err != nil && !errors.Is(err, pgx.ErrNoRows) {
			return err //nolint:wrapcheck // one statement
		}
		if ch.ReleaseSequence == 0 {
			return plxerr.New(plxerr.OutOfRange, "the channel %s serves no release yet, so its first release reaches every device at once; plan one stage of 100%%", sp.channel)
		}
		if err := s.requireWindowFree(ctx, q, ch.ID, sp.start, sp.end); err != nil {
			return err
		}
		return s.requireRoom(ctx, tx, p.OrganizationID, in.AppID)
	})
}
