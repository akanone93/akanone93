// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"fmt"

	"github.com/prometheus/client_golang/prometheus"
)

// The outcomes of an update, the label values of
// plux_ussd_release_updates_total.
const (
	// outcomeOpened is a release that was verified and is ready to run.
	outcomeOpened = "opened"
	// outcomeIncompatible is a genuine release this runtime cannot run.
	outcomeIncompatible = "incompatible"
	// outcomeUnverified is a manifest, document or bundle that is not genuine
	// or is older than one seen before.
	outcomeUnverified = "unverified"
	// outcomeFailed is a call the api role did not answer.
	outcomeFailed = "failed"
	// outcomeRefused is a refusal of the runtime (PLX-6309).
	outcomeRefused = "refused"
	// outcomeNotRetained is a forced rollback to a release that is not held.
	outcomeNotRetained = "rollback_not_retained"
)

// metrics are the numbers of the sync. No label names a customer.
type metrics struct{ updates *prometheus.CounterVec }

// newMetrics registers the metrics with reg; cached returns the number of
// releases in memory.
func newMetrics(reg prometheus.Registerer, cached func() int) (*metrics, error) {
	m := &metrics{updates: prometheus.NewCounterVec(prometheus.CounterOpts{
		Name: "plux_ussd_release_updates_total",
		Help: "Releases, control documents and update metadata a server runtime asked for, by outcome.",
	}, []string{"outcome"})}
	gauge := prometheus.NewGaugeFunc(prometheus.GaugeOpts{
		Name: "plux_ussd_releases_cached",
		Help: "Releases a server runtime keeps decoded in memory.",
	}, func() float64 { return float64(cached()) })
	for _, c := range []prometheus.Collector{m.updates, gauge} {
		if err := reg.Register(c); err != nil {
			return nil, fmt.Errorf("release: register the metrics: %w", err)
		}
	}
	return m, nil
}
