// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"fmt"
	"time"
)

// QuietHours are the part of the day nobody is called in.
type QuietHours struct {
	// Start and End are times of the day, such as "21:00". The hours begin
	// with Start and are over at End, on the next day when End is the earlier
	// one.
	Start, End string
	// TimeZone is the IANA name of the zone they are meant in, such as
	// "Africa/Addis_Ababa".
	TimeZone string
}

// quiet are quiet hours that were read: minutes of the day in a zone.
type quiet struct {
	start, end int
	zone       *time.Location
}

const clockForm = "15:04"

// read checks quiet hours.
func (h QuietHours) read() (quiet, error) {
	start, err := minuteOf(h.Start)
	if err != nil {
		return quiet{}, err
	}
	end, err := minuteOf(h.End)
	if err != nil {
		return quiet{}, err
	}
	if start == end {
		return quiet{}, invalid("the quiet hours begin and end at the same time")
	}
	return zoned(start, end, h.TimeZone)
}

func minuteOf(clock string) (int, error) {
	t, err := time.Parse(clockForm, clock)
	if err != nil || len(clock) != len(clockForm) {
		return 0, invalid(`a time of the quiet hours is not of the form "21:00"`)
	}
	return t.Hour()*60 + t.Minute(), nil
}

// zoned puts quiet hours into their zone. The zone of the server is none: it
// says nothing about where the people are.
func zoned(start, end int, name string) (quiet, error) {
	zone, err := time.LoadLocation(name)
	if err != nil || name == "" || name == "Local" {
		return quiet{}, invalid("the time zone of the quiet hours is not an IANA name, such as Africa/Addis_Ababa")
	}
	return quiet{start: start, end: end, zone: zone}, nil
}

// contains reports whether nobody is called at a time.
func (q quiet) contains(t time.Time) bool {
	local := t.In(q.zone)
	minute := local.Hour()*60 + local.Minute()
	if q.start < q.end {
		return q.start <= minute && minute < q.end
	}
	return minute >= q.start || minute < q.end
}

func clockOf(minute int32) string { return fmt.Sprintf("%02d:%02d", minute/60, minute%60) }
