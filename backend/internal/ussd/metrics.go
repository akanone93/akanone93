// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussd

import (
	"fmt"

	"github.com/prometheus/client_golang/prometheus"
)

// The outcomes of a request, the label values of plux_ussd_requests_total.
const (
	// outcomeAnswered is an event the engine answered.
	outcomeAnswered = "answered"
	// outcomeBusy is a new session refused because the role is stopping.
	outcomeBusy = "busy"
	// outcomeTimeout is an event without an answer within the budget.
	outcomeTimeout = "timeout"
	// outcomeFailed is an event the engine or an adapter failed on.
	outcomeFailed = "failed"
	// outcomeRefused is an HTTP request the adapter turned away, such as one
	// without valid credentials.
	outcomeRefused = "refused"
	// outcomeUnknown is an HTTP request for an adapter that is not configured.
	outcomeUnknown = "unknown_adapter"
)

// kindUnknown is the kind of an adapter whose source names none, and of a
// request that belongs to no adapter.
const kindUnknown = "unknown"

// metrics are the counters of the role. The labels are the kind of the
// adapter and the outcome: neither names a person, a session or a customer.
type metrics struct{ requests *prometheus.CounterVec }

// newMetrics registers the counters with reg.
func newMetrics(reg prometheus.Registerer) (*metrics, error) {
	m := &metrics{requests: prometheus.NewCounterVec(prometheus.CounterOpts{
		Name: "plux_ussd_requests_total",
		Help: "Events and refused requests of the operators' gateways, by adapter kind and outcome.",
	}, []string{"adapter", "outcome"})}
	if err := reg.Register(m.requests); err != nil {
		return nil, fmt.Errorf("register the ussd metrics: %w", err)
	}
	return m, nil
}

// count counts one request.
func (m *metrics) count(kind, outcome string) { m.requests.WithLabelValues(kind, outcome).Inc() }
