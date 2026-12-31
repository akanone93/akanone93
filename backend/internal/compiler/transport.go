// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"regexp"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// transportFeature is required by a bundle with a direct or sealed call
// (SEC-033, ADR-0150): an older runtime would not know the setting and would
// send the call readable.
const transportFeature = "data.transport"

// transportRuntimes lists the runtime each revision of transportFeature
// first shipped in.
var transportRuntimes = []string{"0.7.0"}

// callName is the name of a load or an operation in the application.
var callName = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9_./-]{0,127}$`)

// transports are the ways of a call from the weakest to the strongest.
var transports = []schema.DataSourceTransport{
	schema.DataSourceTransportMapped, schema.DataSourceTransportDirect, schema.DataSourceTransportSealed,
}

func transportRank(t schema.DataSourceTransport) int { return max(slices.Index(transports, t), 0) }

// checkTransport checks the way of a source's calls and of each operation's
// (SEC-033): not weaker than the app's minimumTransport, and for a direct or
// sealed call nothing that needs the gateway to read it or that would stand
// readable beside it.
func (u *unit) checkTransport(pl *plugin, s *schema.DataSource, c *dataConfig, file, ptr string) {
	least := u.minimumTransport()
	cptr := ptr + "/config"
	used := false
	check := func(t schema.DataSourceTransport, at, what string) bool {
		if transportRank(t) < transportRank(least) {
			u.report(plxerr.TransportTooWeak, file, at, "%s is %s, weaker than minimumTransport %s", what, transports[transportRank(t)], least)
		}
		used = used || transportRank(t) > 0
		return transportRank(t) > 0
	}
	bad := func(at, format string, args ...any) {
		u.report(plxerr.DataSourceConfigInvalid, file, at, format, args...)
	}
	if check(s.Transport, ptr+"/transport", "data source \""+s.Name+"\"") {
		u.checkPassedOn(s, c, cptr, bad)
	} else if c.Call != "" {
		bad(cptr+"/call", "only a direct or sealed call has a call name")
	}
	for _, name := range sortedKeys(c.Operations) {
		if op := c.Operations[name]; op != nil {
			u.checkOperationTransport(s, c, name, op, cptr, check, bad)
		}
	}
	if used {
		u.useRevision(transportFeature, transportRuntimes, 1, vctx{file: file, ptr: ptr + "/transport", pl: pl})
	}
}

// checkOperationTransport checks the way of one operation's calls: its own
// transport, or the source's.
func (u *unit) checkOperationTransport(s *schema.DataSource, c *dataConfig, name string, op *operationConfig, cptr string,
	check func(t schema.DataSourceTransport, at, what string) bool, bad func(at, format string, args ...any),
) {
	optr := cptr + plxerr.Pointer("operations", name)
	t := s.Transport
	if op.Transport != "" {
		if !slices.Contains(transports, op.Transport) {
			bad(optr+"/transport", "%q is no transport: mapped, direct or sealed", op.Transport)
			return
		}
		t = op.Transport
	}
	if !check(t, optr+"/transport", "operation \""+name+"\"") {
		if op.Call != "" {
			bad(optr+"/call", "only a direct or sealed call has a call name")
		}
		return
	}
	checkOperationPassedOn(op, optr, bad)
	if transportRank(s.Transport) == 0 {
		u.checkPassedOnSource(s, c, cptr, bad)
	}
}

// minimumTransport is the weakest way the app's security settings allow.
func (u *unit) minimumTransport() schema.DataSourceTransport {
	if sec := u.project.App.Doc.Security; sec != nil && sec.Settings != nil && sec.Settings.MinimumTransport != "" {
		return sec.Settings.MinimumTransport
	}
	return schema.DataSourceTransportMapped
}

// checkPassedOn checks a source whose own load is direct or sealed.
func (u *unit) checkPassedOn(s *schema.DataSource, c *dataConfig, cptr string, bad func(at, format string, args ...any)) {
	u.checkPassedOnSource(s, c, cptr, bad)
	switch {
	case c.Call == "" && len(c.Operations) == 0:
		bad(cptr+"/call", "a direct or sealed source needs the name of its call in the application")
	case c.Call != "" && !callName.MatchString(c.Call):
		bad(cptr+"/call", "%q is no call name: a letter, then up to 127 letters, digits, _ . / -", c.Call)
	}
	for _, p := range []struct {
		set  bool
		name string
	}{{c.Path != "", "path"}, {c.Method != "", "method"}} {
		if p.set {
			bad(cptr+"/"+p.name, "a direct or sealed call has no %s: the gateway would show it", p.name)
		}
	}
}

// checkPassedOnSource checks what every direct or sealed call of the source
// excludes, whoever names the transport.
func (*unit) checkPassedOnSource(s *schema.DataSource, c *dataConfig, cptr string, bad func(at, format string, args ...any)) {
	if s.Kind != schema.DataSourceKindRest && s.Kind != schema.DataSourceKindSSE {
		bad(cptr, "a %s source cannot be direct or sealed; use rest or sse", s.Kind)
	}
	if s.Route == schema.DataSourceRouteDirect {
		bad(cptr, "a direct or sealed call goes through the gateway: route direct excludes it")
	}
	if s.Transaction != nil {
		bad(cptr, "the gateway checks a transaction by reading it, which a direct or sealed call excludes")
	}
	if g := gatewayConfirmation(s.Confirmation); g != nil && !g.OwnChallenge {
		bad(cptr, "the gateway checks a confirmation with the server's challenge by reading the call, which a direct or sealed call excludes; use challenge application")
	}
	if c.OfflineCapable {
		bad(cptr+"/offlineCapable", "a direct or sealed call is not kept in the offline outbox: its pass would be too old when it is sent")
	}
	if len(c.Headers) > 0 {
		bad(cptr+"/headers", "a direct or sealed call has no headers: the gateway would show them")
	}
}

// checkOperationPassedOn checks a direct or sealed operation.
func checkOperationPassedOn(op *operationConfig, optr string, bad func(at, format string, args ...any)) {
	if !callName.MatchString(op.Call) {
		bad(optr+"/call", "a direct or sealed operation needs the name of its call in the application")
	}
	for _, p := range []struct {
		set  bool
		name string
	}{
		{op.Path != "", "path"},
		{op.Method != "", "method"},
		{op.Query != "", "query"},
		{len(op.Headers) > 0, "headers"},
		{op.Transfer != nil, "transfer"},
		{op.OfflineCapable != nil && *op.OfflineCapable, "offlineCapable"},
	} {
		if p.set {
			bad(optr+"/"+p.name, "a direct or sealed operation has no %s", p.name)
		}
	}
}
