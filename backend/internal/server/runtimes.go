// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/runtimes"
)

// buildRuntimes builds the registry of server runtimes (USSD-031 to USSD-033).
// The proofs of their calls share the replay cache of the devices' proofs,
// which only a process with the api role has.
func (k *serviceKit) buildRuntimes(svc *Services) (*runtimes.Service, error) {
	o := runtimes.Options{
		DB: k.db, Audit: k.log, IDs: k.gen, Limits: k.set, Crypter: k.backend, Settings: svc.SecurityConfig, Log: k.work.Log,
	}
	if svc.DeviceTrust != nil {
		o.Replay = svc.DeviceTrust.Replay
	}
	s, err := runtimes.New(o)
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return s, nil
}
