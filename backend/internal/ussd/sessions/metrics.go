// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"fmt"
	"sync"

	"github.com/prometheus/client_golang/prometheus"
)

// The outcomes of an event, the label values of plux_ussd_events_total.
const (
	// outcomeScreen is a screen of an app, outcomeEnded its last one.
	outcomeScreen = "screen"
	outcomeEnded  = "ended"
	// outcomePushed is a session that a push began.
	outcomePushed = "pushed"
	// outcomeMenu is the menu of a code that several apps share.
	outcomeMenu = "menu"
	// outcomeClosed is a session that the person or the network ended.
	outcomeClosed = "closed"
	// outcomeProven is the dial that proved a short code.
	outcomeProven = "proven"
	// The refusals.
	outcomeUnknownCode = "unknown_code"
	outcomeExpired     = "expired"
	outcomePaused      = "paused"
	// outcomeOverloaded is a new session there was no room for, outcomeLimited
	// one of a person who had too many.
	outcomeOverloaded  = "overloaded"
	outcomeLimited     = "limited"
	outcomeUnavailable = "unavailable"
	outcomeFailed      = "failed"
)

// unknownCode is the label of an event whose code is not known to be in
// service. What was dialled is no label: callers would choose the number of series.
const unknownCode = "unknown"

// metrics are the counters of the sessions. The labels name a connection and
// one of the short codes in service, never a person or a session.
type metrics struct {
	events   *prometheus.CounterVec
	answered prometheus.Histogram
	// codes are the short codes that were in service, which are labels.
	codes sync.Map
}

// newMetrics registers the series with reg.
func newMetrics(reg prometheus.Registerer, g *guard) (*metrics, error) {
	m := &metrics{
		events: prometheus.NewCounterVec(prometheus.CounterOpts{
			Name: "plux_ussd_events_total",
			Help: "Events of USSD sessions, by connection, short code and outcome.",
		}, []string{"adapter", "code", "outcome"}),
		answered: prometheus.NewHistogram(prometheus.HistogramOpts{
			Name:    "plux_ussd_answer_duration_seconds",
			Help:    "Time from a gateway's event to its screen, the customers' APIs included.",
			Buckets: []float64{0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2, 3, 5, 7.5, 10, 20, 40},
		}),
	}
	running := prometheus.NewGaugeFunc(prometheus.GaugeOpts{
		Name: "plux_ussd_events_running",
		Help: "Events of USSD sessions that are being answered.",
	}, func() float64 { return float64(g.running.Load()) })
	for _, c := range []prometheus.Collector{m.events, m.answered, running} {
		if err := reg.Register(c); err != nil {
			return nil, fmt.Errorf("sessions: register the metrics: %w", err)
		}
	}
	return m, nil
}

// count counts one event.
func (m *metrics) count(adapterID, code, outcome string) {
	m.events.WithLabelValues(adapterID, code, outcome).Inc()
}

// label is the label of a dialled code.
func (m *metrics) label(code string) string {
	if _, ok := m.codes.Load(code); ok {
		return code
	}
	return unknownCode
}
