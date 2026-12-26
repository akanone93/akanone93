// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

const (
	// decoration is the category of the widgets that show something of their
	// own, such as a picture; the other silent widgets only arrange.
	decoration = "display"
	// nativeSlot is what a node is that a host's native view fills.
	nativeSlot = "NativeSlot"
)

// MockHost is a Host of a preview: a data source has the design-time value
// of its development bundle and nothing is sent to an API, whatever the
// document says (DAT-080). An operation then succeeds without an output, as
// it does on a device that shows mocks.
type MockHost interface {
	// Mocked marks the host.
	Mocked()
}

func (s *Session) onMocks() bool {
	_, ok := s.host.(MockHost)
	return ok
}

// showMock puts the design-time value into a source. It has the type of the
// source already, so that neither the selector nor the transform applies.
func (*dataLoader) showMock(sc *scopeState, spec *sourceSpec) error {
	if !spec.mocked {
		return stepError(kindCustom, plxerr.DataSourceUnavailable, "source %s has no design-time value", spec.model.name)
	}
	value, err := mapJSON(spec.model.typ, jsonOf(spec.mock), "mock")
	if err != nil {
		return err
	}
	sc.setData(spec.model.name, pxl.Map{"value": value, "loading": false, "error": nil, "hasMore": false, "status": "ready"})
	return nil
}

// LeftOutReason says why an element of a page is not on the screen.
type LeftOutReason string

// The reasons.
const (
	// LeftOutHidden is an element the developer hid on the channel.
	LeftOutHidden LeftOutReason = "hidden"
	// LeftOutReplaced is one whose alternative is shown instead.
	LeftOutReplaced LeftOutReason = "replaced"
	// LeftOutBlocked is one the channel cannot run (CHN-005).
	LeftOutBlocked LeftOutReason = "blocked"
	// LeftOutSilent is one that has nothing to say as text, such as an icon
	// (CHN-004).
	LeftOutSilent LeftOutReason = "silent"
)

// LeftOut is an element of a page that the channel does not show.
type LeftOut struct {
	NodeID, Element string
	Reason          LeftOutReason
	// Detail is the registry's explanation for a blocked element.
	Detail string
}

// leave notes an element that is not shown, once for all the rows of a list.
func (w *walker) leave(n *nodeModel, reason LeftOutReason, detail string) {
	out := LeftOut{NodeID: n.id, Reason: reason, Detail: detail}
	if widget := widgetsByID()[n.widget]; widget != nil {
		out.Element = widget.Type
	} else if n.component == "" {
		out.Element = nativeSlot
	}
	if !slices.Contains(w.left, out) {
		w.left = append(w.left, out)
	}
}

// Place is where a person is in an app. All of it is empty on the screens
// around the pages, such as the home menu.
type Place struct {
	// Plugin and Page are keys, and PageID the page's identifier.
	Plugin, Page, PageID, Route string
}

// Place is the page the person sees.
func (c *Conversation) Place() Place {
	top := c.s.top()
	if top == nil || c.isAround() {
		return Place{}
	}
	m := top.model
	return Place{Plugin: m.plugin.key, Page: m.key, PageID: m.id, Route: m.route}
}

// LeftOut are the elements of the page that the channel does not show, in
// reading order.
func (c *Conversation) LeftOut() []LeftOut {
	top := c.s.top()
	if top == nil || c.isAround() || c.s.handedOff != nil {
		return nil
	}
	return c.s.walk(top).left
}

// TraceText is a value of a trace as JSON; empty when it has no JSON form.
func TraceText(v pxl.Value) string {
	data, err := writeJSON(v)
	if err != nil {
		return ""
	}
	return string(data)
}
