// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: USSD-029.
func TestQuietHours_USSD_029(t *testing.T) {
	t.Parallel()
	night := QuietHours{Start: "21:00", End: "07:30", TimeZone: "Africa/Addis_Ababa"}
	noon := QuietHours{Start: "12:00", End: "13:00", TimeZone: "UTC"}
	// New York is on summer time from 8 March to 1 November 2026.
	summer := QuietHours{Start: "21:00", End: "07:30", TimeZone: "America/New_York"}
	for _, c := range []struct {
		name  string
		hours QuietHours
		at    string
		want  bool
	}{
		{"the last second before they begin", night, "2026-10-21T17:59:59Z", false},
		{"their first second", night, "2026-10-21T18:00:00Z", true},
		{"after midnight", night, "2026-10-21T23:00:00Z", true},
		{"their last second", night, "2026-10-22T04:29:59Z", true},
		{"the first second after them", night, "2026-10-22T04:30:00Z", false},
		{"before hours within a day", noon, "2026-10-21T11:59:59Z", false},
		{"within a day", noon, "2026-10-21T12:30:00Z", true},
		{"after hours within a day", noon, "2026-10-21T13:00:00Z", false},
		{"in summer time", summer, "2026-07-01T01:00:00Z", true},
		{"the same time of the server in winter", summer, "2026-12-01T01:00:00Z", false},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			q, err := c.hours.read()
			if err != nil {
				t.Fatal(err)
			}
			at, err := time.Parse(time.RFC3339, c.at)
			if err != nil {
				t.Fatal(err)
			}
			if got := q.contains(at); got != c.want {
				t.Errorf("quiet at %s: %t, want %t", c.at, got, c.want)
			}
		})
	}
}

// Verifies: USSD-029.
func TestSettingsForm_USSD_029(t *testing.T) {
	t.Parallel()
	valid := Settings{RegisteredName: "Demo Bank", QuietHours: QuietHours{Start: "21:00", End: "07:00", TimeZone: "Africa/Addis_Ababa"}}
	if _, err := valid.check(); err != nil {
		t.Fatalf("valid settings: %v", err)
	}
	for name, change := range map[string]func(*Settings){
		"no name":            func(s *Settings) { s.RegisteredName = "" },
		"a name of spaces":   func(s *Settings) { s.RegisteredName = "  " },
		"a name with a line": func(s *Settings) { s.RegisteredName = "Demo\nBank" },
		"a name of 31 characters": func(s *Settings) {
			s.RegisteredName = "ደደደደደደደደደደደደደደደደደደደደደደደደደደደደደደደ"
		},
		"no hours":               func(s *Settings) { s.QuietHours = QuietHours{} },
		"hours without length":   func(s *Settings) { s.QuietHours.End = "21:00" },
		"a time of another form": func(s *Settings) { s.QuietHours.Start = "9:00" },
		"a time that is none":    func(s *Settings) { s.QuietHours.Start = "24:00" },
		"no zone":                func(s *Settings) { s.QuietHours.TimeZone = "" },
		"the zone of the server": func(s *Settings) { s.QuietHours.TimeZone = "Local" },
		"an unknown zone":        func(s *Settings) { s.QuietHours.TimeZone = "Mars/Olympus" },
	} {
		s := valid
		change(&s)
		_, err := s.check()
		if code, _ := plxerr.CodeOf(err); code != plxerr.InvalidFormat {
			t.Errorf("%s: %v, want %s", name, err, plxerr.InvalidFormat)
		}
	}
}
