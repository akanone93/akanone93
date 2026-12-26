// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"encoding/json"
	"strconv"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// settings resolves the names of a connection's settings.
type settings struct {
	profile      profile.Profile
	values, smpp map[string]string
	err          error
}

func (s *settings) load() error {
	if len(s.profile.SMPP) == 0 {
		return nil
	}
	if err := json.Unmarshal(s.profile.SMPP, &s.smpp); err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the profile %s has an unreadable SMPP part", s.profile.ID)
	}
	return nil
}

func (s *settings) str(name string) string {
	if v := s.values[name]; v != "" {
		return v
	}
	if v := s.smpp[name]; v != "" {
		return v
	}
	return s.profile.Value(nil, name)
}

func (s *settings) bad(name string) {
	s.err = plxerr.New(plxerr.InvalidFormat, "the SMPP setting %s is not usable", name)
}

// num reads a number; every SMPP setting fits in two octets.
func (s *settings) num(name string, fallback int) int {
	v := s.str(name)
	if v == "" {
		return fallback
	}
	n, err := strconv.ParseUint(v, 10, 16)
	if err != nil {
		s.bad(name)
	}
	return int(n)
}

func (s *settings) duration(name string) time.Duration {
	v := s.str(name)
	if v == "" {
		return 0
	}
	d, err := time.ParseDuration(v)
	if err != nil || d < 0 {
		s.bad(name)
	}
	return d
}
