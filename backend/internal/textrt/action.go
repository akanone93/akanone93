// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// This file is where the parts of the executor meet. The view turns the page
// on top into a screen and a reply into an event; the runner runs the graphs
// of events; the handlers are the actions; the loader fills data sources.
// None of them knows how another works.

// runner runs action graphs with the semantics of ACT-001 to ACT-007. A run
// that needs the person asks a question and waits, over as many replies and
// instances as it takes: it is part of the snapshot. While a question is
// open no other graph starts.
type runner interface {
	// open goes to a page: its parameters are checked, its guards run and may
	// send the person elsewhere, its data is loaded and its first lifecycle
	// graphs run. A page the person may not see ends on the screen that says
	// where to find it, never on an error (CHN-008).
	open(ctx context.Context, p *pageModel, params pxl.Map, sensitive map[string]bool) error
	// back leaves the page on top, as a device's back does; false when there
	// is nothing below it.
	back(ctx context.Context) bool
	// fire runs the graph of a handler. sensitive says that the event's
	// payload is, or was computed from, a sensitive value. A failure is
	// reported by the run itself and shown as the graph decides.
	fire(ctx context.Context, h *handlerModel, env evalEnv, event pxl.Value, sensitive bool)
	// asked is the question a run waits for, or nil.
	asked() *question
	// answer gives the reply to that question and goes on with the run.
	answer(ctx context.Context, a answer)
}

// loader fills the data sources of a scope (DAT-001).
type loader interface {
	// load fetches the sources of a scope that has just been opened, and puts
	// each result, or its error, under its name with setData.
	load(ctx context.Context, s *scopeState)
}

// questionKind says what a question asks for.
type questionKind string

const (
	// questionPIN asks for the PIN (USSD-020), and questionApproval for the
	// PIN that confirms what Lines show (USSD-027). The answer's secret goes
	// to the institution and nowhere else.
	questionPIN      questionKind = "pin"
	questionApproval questionKind = "approval"
	// questionChoice asks for one of Choices.
	questionChoice questionKind = "choice"
)

// question is what a step asks the person. It is stored with the run, so it
// never holds a secret or a sensitive value.
type question struct {
	Kind  questionKind `json:"kind"`
	Title string       `json:"title,omitempty"`
	Lines []string     `json:"lines,omitempty"`
	// Notice is a warning that is never cut off, such as that the PIN can be
	// seen while it is typed (USSD-039); Error says why the last answer was
	// refused.
	Notice  string   `json:"notice,omitempty"`
	Error   string   `json:"error,omitempty"`
	Label   string   `json:"label,omitempty"`
	Choices []string `json:"choices,omitempty"`
	// Secret is there when the institution's own gateway takes the answer.
	Secret *secretState `json:"secret,omitempty"`
	// Data is what the action needs to go on, for itself.
	Data json.RawMessage `json:"data,omitempty"`
}

// answer is the reply to a question.
type answer struct {
	// cancelled says that the person went back instead.
	cancelled bool
	choice    int
	// secret is what was typed for a PIN, for this one call.
	secret string
	// sealed is there in its place when the institution's own gateway took
	// it.
	sealed *screen.Sealed
}

// String hides the secret from every form of print.
func (answer) String() string { return "answer" }

// GoString hides the secret as well.
func (a answer) GoString() string { return a.String() }

// actionCall is one execution of a step.
type actionCall struct {
	session *Session
	action  *registry.Action
	step    *stepModel
	// env sees everything the step's inputs do: `event`, `steps`, `item`,
	// `index`, `params` and the run's variables too.
	env evalEnv
	// plugin is the plugin the graph belongs to; nil for a graph of the app.
	plugin *pluginModel
	// input holds the evaluated inputs by name, and sensitive the names of
	// those that read a sensitive value.
	input     pxl.Map
	sensitive map[string]bool
	// raw is an input as it stands in the document, for one that is evaluated
	// once per record, such as the `where` of dbQuery; nil when it is absent.
	raw func(name string) *valueModel
	// key is the same for a repeated run of this execution of the step and
	// differs from every other one's (CHN-014).
	key string
}

// anySensitive reports whether an input read a sensitive value, so that what
// is computed from the inputs is sensitive too.
func (c *actionCall) anySensitive() bool { return len(c.sensitive) > 0 }

// recorded says whether the value of an input may be in a trace, a log or an
// event (SCH-012).
func (c *actionCall) recorded(input string) bool {
	return !c.sensitive[input] && !c.step.redacts(input)
}

// actionResult is how a step succeeded, or that it has to ask first.
type actionResult struct {
	output pxl.Value
	// sensitive keeps the output out of traces and of the snapshot.
	sensitive bool
	// branch is the named successor an action such as `switch` takes; empty
	// for the step's own edges.
	branch string
	// stop ends the graph with output as its result, as the action of the
	// same name does.
	stop bool
	// ask, when set, is a question; the other members are ignored and the
	// step goes on with the handler's answered.
	ask *question
}

// actionHandler implements an action. An error with a Plux code becomes the
// step's error, as it does on a device: it is retried by the step's policy,
// then taken by onError.
type actionHandler struct {
	run func(ctx context.Context, c *actionCall) (actionResult, error)
	// answered goes on after a question; nil for an action that asks none.
	answered func(ctx context.Context, c *actionCall, q question, a answer) (actionResult, error)
}

// notice is a line the next screen begins with, from showSnackbar, showToast
// or announce. It stays until the person has replied to that screen.
type notice struct {
	Text string `json:"text"`
	// sensitive keeps the line out of the snapshot.
	sensitive bool
}
