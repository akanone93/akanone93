// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// endings are the marks of the test: when the person's sessions were ended.
type endings struct {
	at    time.Time
	err   error
	named int
}

func (e *endings) Person(_ context.Context, _, app, environment, who string) (string, error) {
	if e.named++; app == "" || environment == "" || who != number {
		return "", errors.New("another person")
	}
	return "somebody", nil
}

func (e *endings) Ended(_ context.Context, person string, began time.Time) (bool, error) {
	return person == "somebody" && !began.After(e.at), e.err
}

// Verifies: USSD-020.
//
// The application ends a session with the person's next reply; the one they dial
// afterwards goes on. The person is named once in a session.
func TestTheApplicationEndsASession_USSD_020(t *testing.T) {
	t.Parallel()
	now, clock := clocked()
	ends := &endings{}
	r := newRig(t, clock, func(o *sessions.Options) { o.Parts.Endings = ends })
	r.dial("*847#").choose("My money").ends(false)
	*now = now.Add(time.Second)
	r.choose("Send").ends(false)
	if ends.named != 1 {
		t.Errorf("the person was named %d times in a session, want once", ends.named)
	}
	ends.at = *now
	r.types("5").sees(textchan.Notice(textchan.NoticeExpired, "en")).ends(true)
	*now = now.Add(time.Second)
	r.dial("*847#").choose("My money").ends(false)
}

// Verifies: USSD-020.
//
// A session does not go on while nobody can say whether it was ended.
func TestUnknownEndsStopASession_USSD_020(t *testing.T) {
	t.Parallel()
	ends := &endings{}
	r := newRig(t, func(o *sessions.Options) { o.Parts.Endings = ends })
	r.dial("*847#").ends(false)
	ends.err = errors.New("the cache is away")
	r.choose("My money").ends(true)
}
