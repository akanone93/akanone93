// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"errors"
	"fmt"

	"github.com/prometheus/client_golang/prometheus"
)

// The reasons a session ends. A session that nobody comes back to expires in
// the cache and is counted by none: begun less ended is what expired or is
// still live.
const (
	reasonCompleted   = "completed"
	reasonEnded       = "ended"
	reasonAborted     = "aborted"
	reasonReplaced    = "replaced"
	reasonScreens     = "screens"
	reasonFailed      = "failed"
	reasonBudget      = "budget"
	reasonDetached    = "detached"
	reasonUnavailable = "unavailable"
)

// metrics are the engine's series. The labels are fixed here: a series never
// carries an app, a person or a session.
type metrics struct {
	begun    prometheus.Counter
	ended    *prometheus.CounterVec
	step     prometheus.Observer
	detached prometheus.Gauge
}

// newMetrics registers the series with reg. The engines of several channels
// share them, so a series that is already there is used.
func newMetrics(reg prometheus.Registerer, channel string) (*metrics, error) {
	begun, err := register(reg, prometheus.NewCounterVec(prometheus.CounterOpts{
		Name: "plux_text_sessions_begun_total",
		Help: "Text sessions begun, by channel.",
	}, []string{"channel"}))
	if err != nil {
		return nil, err
	}
	ended, err := register(reg, prometheus.NewCounterVec(prometheus.CounterOpts{
		Name: "plux_text_sessions_ended_total",
		Help: "Text sessions ended, by channel and reason. Expired sessions are not counted.",
	}, []string{"channel", "reason"}))
	if err != nil {
		return nil, err
	}
	step, err := register(reg, prometheus.NewHistogramVec(prometheus.HistogramOpts{
		Name:    "plux_text_step_duration_seconds",
		Help:    "Time from a gateway's delivery to its text, by channel.",
		Buckets: []float64{0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2, 3, 5, 7.5, 10, 20, 40},
	}, []string{"channel"}))
	if err != nil {
		return nil, err
	}
	detached, err := register(reg, prometheus.NewGaugeVec(prometheus.GaugeOpts{
		Name: "plux_text_detached_runs",
		Help: "Runs that go on after their session has closed and report by message, by channel.",
	}, []string{"channel"}))
	if err != nil {
		return nil, err
	}
	return &metrics{
		begun:    begun.WithLabelValues(channel),
		ended:    ended.MustCurryWith(prometheus.Labels{"channel": channel}),
		step:     step.WithLabelValues(channel),
		detached: detached.WithLabelValues(channel),
	}, nil
}

// register adds c to reg, or returns the collector that is there already.
func register[C prometheus.Collector](reg prometheus.Registerer, c C) (C, error) {
	err := reg.Register(c)
	var already prometheus.AlreadyRegisteredError
	if errors.As(err, &already) {
		if existing, ok := already.ExistingCollector.(C); ok {
			return existing, nil
		}
	}
	if err != nil {
		return c, fmt.Errorf("textchan: register the metrics of text sessions: %w", err)
	}
	return c, nil
}
