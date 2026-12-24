// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package profiles

import (
	"context"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// PushConsents tells who may be pushed to (USSD-029): the people whose answer
// on the channel is yes. Somebody who never answered has not agreed.
type PushConsents struct{}

var _ push.Consents = PushConsents{}

// MayPush reads the answer of a person. A transaction of the ussd role sees the
// profiles of one environment only, so for the reading it is narrowed to that
// one.
func (PushConsents) MayPush(ctx context.Context, tx pgx.Tx, s push.Scope, person string) (bool, error) {
	p, err := placeOf(s.Organization, s.App, s.Environment)
	if err != nil {
		return false, err
	}
	whole, err := storage.TenantOf(ctx, tx)
	if err != nil {
		return false, fmt.Errorf("profiles: %w", err)
	}
	narrow := whole
	narrow.OrganizationID, narrow.AppID, narrow.EnvironmentID = s.Organization, s.App, s.Environment
	if err := storage.Rescope(ctx, tx, narrow); err != nil {
		return false, fmt.Errorf("profiles: %w", err)
	}
	row, err := dbgen.New(tx).GetTextChannelProfile(ctx, dbgen.GetTextChannelProfileParams{
		OrganizationID: p.org, AppID: p.app, EnvironmentID: p.env, Channel: registry.ChannelUSSD, PersonHash: person,
	})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return false, fmt.Errorf("profiles: read the consent: %w", err)
	}
	if err := storage.Rescope(ctx, tx, whole); err != nil {
		return false, fmt.Errorf("profiles: %w", err)
	}
	return textrt.Consent(row.Consent) == textrt.ConsentGranted, nil
}
