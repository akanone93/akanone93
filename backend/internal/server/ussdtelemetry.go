// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"fmt"
	"log/slog"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

// meterInterval is how often the counts of the text channels are written, and
// so how much of them a crash can lose.
const meterInterval = 10 * time.Second

// ussdTelemetry takes what happens in the sessions to the analytics, the meters
// and the dev tools (CHN-022, CHN-030, USSD-038).
type ussdTelemetry struct {
	exporter *telemetry.Exporter
	meter    *textmeter.Meter
	log      *slog.Logger
}

// ussdRecords writes to the store the analytics are read from; nil is the
// database of the role.
func (s *Server) ussdRecords(b ussdBase, store analytics.Store) (*ussdTelemetry, error) {
	if store == nil {
		store = analytics.NewPostgres(b.db, nil)
	}
	meter, err := textmeter.New(textmeter.NewPostgres(b.db, time.Now), b.ids, time.Now)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	exporter, err := telemetry.New(telemetry.Options{
		Events: store, Dev: telemetry.NewPostgres(b.db, time.Now), Counter: meter, IDs: b.ids, Now: time.Now,
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	if b.metrics != nil {
		dropped := prometheus.NewCounterFunc(prometheus.CounterOpts{
			Name: "plux_ussd_telemetry_dropped_total",
			Help: "Telemetry events of text sessions lost to a full buffer or a failed write.",
		}, func() float64 { return float64(exporter.Dropped()) })
		if err := b.metrics.Register(dropped); err != nil {
			return nil, fmt.Errorf("server: ussd: %w", err)
		}
	}
	return &ussdTelemetry{exporter: exporter, meter: meter, log: s.log.With("component", "ussd-telemetry")}, nil
}

// export and count write until the context ends, and then what is left.
func (t *ussdTelemetry) export(ctx context.Context) { t.exporter.Run(ctx, t.failed(ctx, "events")) }

func (t *ussdTelemetry) count(ctx context.Context) {
	t.meter.Run(ctx, meterInterval, t.failed(ctx, "counts"))
}

func (t *ussdTelemetry) failed(ctx context.Context, what string) func(error) {
	return func(err error) {
		t.log.WarnContext(ctx, "the telemetry of the text sessions could not be written", slog.String("what", what), slog.Any("error", err))
	}
}

// pushSent and smsSent meter what the operators took.
func (t *ussdTelemetry) pushSent(at push.Scope) {
	t.exporter.Session(telemetry.Session{Organization: at.Organization, App: at.App, Environment: at.Environment}).Push()
}

func (t *ussdTelemetry) smsSent(at messaging.Scope, segments int) {
	t.exporter.Session(telemetry.Session{Organization: at.Organization, App: at.App, Environment: at.Environment}).SMS(segments)
}
