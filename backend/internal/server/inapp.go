// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/riverqueue/river"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/jobs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/push"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
)

// approvalOff is the value of ussdInAppApproval that asks for no approval in the
// app, the default of the standard profile.
const approvalOff = "off"

// buildInApp builds what keeps the actions that wait for a person in the
// registered app (USSD-028), and has the token exchange tell it who is signed in
// on a device. A process without a gateway serves no device and keeps none.
func buildInApp(k *serviceKit, svc *Services) (*inapp.Service, error) {
	if svc.Gateway == nil || svc.Gateway.Exchange == nil {
		return nil, nil //nolint:nilnil // the process serves no devices
	}
	exchange := svc.Gateway.Exchange
	out, err := inapp.New(inapp.Options{
		DB: k.db, Crypter: k.backend, Audit: k.log, IDs: k.gen, Keys: svc.Devices, Users: exchange.Tokens,
		Production: exchange.Production, Limits: configLimits(svc.Tenancy, k.set), Notifier: svc.Push,
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	exchange.SignedIn = out.SignedIn
	exchange.Use(gateway.ApprovalAudience, func(ctx context.Context, d device.Identity) error {
		v, _, err := svc.SecurityConfig.Effective(ctx, d.AppID, d.EnvironmentID)
		if err != nil {
			return fmt.Errorf("server: the security configuration: %w", err)
		}
		if v.Get(settings.UssdInAppApproval).Text() == approvalOff {
			return plxerr.New(plxerr.PreconditionFailed, "the security setting %s of the environment is off", settings.UssdInAppApproval) //nolint:wrapcheck // a new Plux error
		}
		return nil
	})
	return out, nil
}

// EnqueueApproval adds the notification of an approval to the control queue, so
// that a person who holds their phone does not wait behind a publish.
func (p pushQueue) EnqueueApproval(ctx context.Context, tx pgx.Tx, job push.ApprovalJob) error {
	return p.q.insert(ctx, tx, job, jobs.QueueControl)
}

// approvalPushWorker notifies the devices of a person that something waits.
type approvalPushWorker struct {
	river.WorkerDefaults[push.ApprovalJob]
	svc *Services
}

// Work sends the notifications of one job.
func (w *approvalPushWorker) Work(ctx context.Context, job *river.Job[push.ApprovalJob]) error {
	return w.svc.Push.SendApproval(ctx, job.Args) //nolint:wrapcheck // a domain error
}
