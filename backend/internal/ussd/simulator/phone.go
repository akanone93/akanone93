// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"context"
	"errors"
	"io"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
)

// person is the number the simulated person calls from.
const person = "+251911000000"

// masked stands for a secret that was typed.
const masked = "****"

// Driver answers the simulated operator's events; an App is one.
type Driver interface {
	adapter.Handler
	// Secret reports whether the screen answered last asks for a secret.
	Secret() bool
	// Problems are the codes of what went wrong in the last step.
	Problems() []string
}

// Phone is a person's phone with one session at a time.
type Phone struct {
	operator *sim.Adapter
	driver   Driver
	session  string
}

// NewPhone connects a phone to a driver through a simulated operator.
func NewPhone(d Driver) *Phone {
	operator := sim.New(adapter.Config{ID: "simulator"})
	operator.Attach(d)
	return &Phone{operator: operator, driver: d}
}

// Dial starts a session, such as with "*847#". The digits after the short
// code choose from the first screens.
func (p *Phone) Dial(ctx context.Context, code string) (adapter.Reply, error) {
	session, reply, err := p.operator.Dial(ctx, person, code)
	p.session = session
	return reply, err //nolint:wrapcheck // the driver's error
}

// Send answers the last screen.
func (p *Phone) Send(ctx context.Context, text string) (adapter.Reply, error) {
	return p.operator.Send(ctx, p.session, text) //nolint:wrapcheck // the driver's error
}

// Hang ends the session.
func (p *Phone) Hang(ctx context.Context) error {
	return p.operator.Hang(ctx, p.session) //nolint:wrapcheck // the driver's error
}

// Script drives a session and says what each screen must be; an absent
// expectation checks nothing.
type Script struct {
	Dial   string       `json:"dial"`
	Expect *string      `json:"expect"`
	Steps  []ScriptStep `json:"steps"`
}

// ScriptStep is one reply of a script.
type ScriptStep struct {
	Reply  string  `json:"reply"`
	Expect *string `json:"expect"`
}

// Shown is a screen of a session that was played; a secret reply is masked.
type Shown struct {
	Reply string `json:"reply"`
	Text  string `json:"text"`
	End   bool   `json:"end"`
	// Expected is set when the screen differs from the script's.
	Expected *string `json:"expected,omitempty"`
	// Problems are the codes of what went wrong.
	Problems []string `json:"problems,omitempty"`
}

// PlayOptions says how a session is played from its first screen to its last.
type PlayOptions struct {
	// Dial is what to dial; a script's own when it is empty.
	Dial string
	// Script gives the replies; without one Ask is asked for each.
	Script *Script
	// Ask reads a reply. A secret one must not be echoed. io.EOF hangs up.
	Ask func(secret bool) (string, error)
	// Show takes every screen.
	Show func(Shown)
}

// Play plays a session until it ends, the script does or the person hangs
// up. A screen that is not the expected one is PLX-9502.
func (p *Phone) Play(ctx context.Context, o PlayOptions) error {
	var first ScriptStep
	dial := o.Dial
	if o.Script != nil {
		first.Expect = o.Script.Expect
		if dial == "" {
			dial = o.Script.Dial
		}
	}
	reply, err := p.Dial(ctx, dial)
	if err != nil {
		return err
	}
	if err := p.show(o, 1, first, reply); err != nil {
		return err
	}
	for i := 0; ; i++ {
		secret := p.driver.Secret()
		step, done, err := o.next(i, reply.End, secret)
		if errors.Is(err, io.EOF) {
			return p.Hang(ctx)
		}
		if err != nil || done {
			return err
		}
		if reply, err = p.Send(ctx, step.Reply); err != nil {
			return err
		}
		if secret {
			step.Reply = masked
		}
		if err := p.show(o, i+2, step, reply); err != nil {
			return err
		}
	}
}

// show reports the n-th screen and compares it with what the step expects.
func (p *Phone) show(o PlayOptions, n int, after ScriptStep, got adapter.Reply) error {
	s := Shown{Reply: after.Reply, Text: got.Text, End: got.End, Problems: p.driver.Problems()}
	differs := after.Expect != nil && strings.TrimRight(*after.Expect, "\n") != strings.TrimRight(got.Text, "\n")
	if differs {
		s.Expected = after.Expect
	}
	o.Show(s)
	if differs {
		return plxerr.New(plxerr.USSDScriptFailed, "screen %d is not the expected one; expected:\n%s", n, *after.Expect)
	}
	return nil
}

// next is the i-th reply, or done when there is none.
func (o PlayOptions) next(i int, ended, secret bool) (step ScriptStep, done bool, err error) {
	switch {
	case o.Script != nil && i == len(o.Script.Steps), o.Script == nil && ended:
		return ScriptStep{}, true, nil
	case o.Script != nil && ended:
		return ScriptStep{}, false, plxerr.New(plxerr.USSDScriptFailed, "the session ended with %d steps of the script left", len(o.Script.Steps)-i)
	case o.Script != nil:
		return o.Script.Steps[i], false, nil
	}
	text, err := o.Ask(secret)
	return ScriptStep{Reply: text}, false, err
}
