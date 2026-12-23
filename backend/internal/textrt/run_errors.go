// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"errors"
	"fmt"
	"strconv"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// runFailure is the error of a step: a PluxActionError of the document model.
type runFailure struct {
	kind    fbs.ErrorKind
	code    plxerr.Code
	message string
	// own is the code a function or the institution gave, and status that of
	// an HTTP answer, zero for none.
	own    string
	status int64
	// messageKey is the translation of a business error's message (FN-022).
	messageKey string
}

// Error gives the code and the message, which never holds a value.
func (e *runFailure) Error() string { return fmt.Sprintf("%s: %s", e.code, e.message) }

// fail is a step's failure with the kind its code stands for.
func fail(code plxerr.Code, format string, args ...any) *runFailure {
	return &runFailure{kind: kindOf(code), code: code, message: fmt.Sprintf(format, args...)}
}

// failureOf reads the error of a handler. A handler adds what a page can
// read with the details `code`, `status`, `messageKey` and, where the code
// does not say it, `kind`.
func failureOf(err error) *runFailure {
	var own *runFailure
	if errors.As(err, &own) {
		return own
	}
	var e *plxerr.Error
	if !errors.As(err, &e) {
		// What it says may repeat what the person typed.
		return fail(plxerr.ActionCustomError, "the action failed")
	}
	out := fail(e.Code, "%s", e.Message)
	out.own, out.messageKey = e.Details["code"], e.Details["messageKey"]
	if n, err := strconv.ParseInt(e.Details["status"], 10, 64); err == nil {
		out.status = n
	}
	if k, ok := errorKinds[e.Details["kind"]]; ok {
		out.kind = k
	}
	return out
}

// errorKinds are the kinds by the name a page reads.
var errorKinds = map[string]fbs.ErrorKind{
	"network": fbs.ErrorKindNetwork, "http": fbs.ErrorKindHttp, "timeout": fbs.ErrorKindTimeout,
	"validation": fbs.ErrorKindValidation, "function": fbs.ErrorKindFunction, "permission": fbs.ErrorKindPermission,
	"cancelled": fbs.ErrorKindCancelled, "custom": fbs.ErrorKindCustom,
}

// kindName is the member of PluxErrorKind.
func kindName(k fbs.ErrorKind) string {
	for name, x := range errorKinds {
		if x == k {
			return name
		}
	}
	return "custom"
}

// kindOf is the kind the device gives an error with a code.
func kindOf(code plxerr.Code) fbs.ErrorKind {
	switch code {
	case plxerr.DataNetworkFailed, plxerr.GatewayRateLimited, plxerr.UserTokenInvalid:
		return fbs.ErrorKindNetwork
	case plxerr.DataHTTPError, plxerr.DataGraphQLError, plxerr.DataUnauthorised, plxerr.GatewayUpstreamUnknown, plxerr.GatewayUpstreamFailed:
		return fbs.ErrorKindHttp
	case plxerr.ActionTimeout, plxerr.DataRequestTimeout:
		return fbs.ErrorKindTimeout
	case plxerr.ActionValueInvalid, plxerr.ForEachLimitExceeded, plxerr.StateWriteTypeMismatch, plxerr.FormInvalid,
		plxerr.DataMappingFailed, plxerr.DataSizeExceeded, plxerr.PropValueInvalid:
		return fbs.ErrorKindValidation
	case plxerr.FunctionBusinessError, plxerr.FunctionOutputInvalid:
		return fbs.ErrorKindFunction
	case plxerr.DataDomainBlocked, plxerr.DirectDataSourceRefused, plxerr.FunctionCapabilityDenied, plxerr.DeviceCapabilityBlocked,
		plxerr.DevicePermissionDenied, plxerr.TransactionRequiresGateway, plxerr.OpenURLBlocked:
		return fbs.ErrorKindPermission
	case plxerr.ActionCancelled:
		return fbs.ErrorKindCancelled
	default:
		return fbs.ErrorKindCustom
	}
}

// value is what `steps.<id>.error` and the event of an error handler hold.
func (e *runFailure) value() pxl.Map {
	out := pxl.Map{"kind": kindName(e.kind), "message": e.message, "code": nil, "status": nil}
	if e.own != "" {
		out["code"] = e.own
	}
	if e.status != 0 {
		out["status"] = e.status
	}
	if e.messageKey != "" {
		out["messageKey"] = e.messageKey
	}
	return out
}

// report is the error as telemetry has it.
func (e *runFailure) report(details map[string]string) error {
	out := &plxerr.Error{Code: e.code, Message: e.message}
	for k, v := range details {
		if v != "" {
			out = out.WithDetail(k, v)
		}
	}
	return out
}

// handledFailure is the error an error handler runs for. When the handler
// does not take it, the next owner's is asked (ACT-020).
type handledFailure struct {
	failure *runFailure
	owner   errorOwner
	page    *pageInstance
	plugin  *pluginModel
}

// errorOwner is who has an error handler: the page first.
type errorOwner int

const (
	ownerPage errorOwner = iota
	ownerPlugin
	ownerApp
	ownerNone
)

// failed reports how a run failed and hands the error to the handlers of the
// page, the plugin and the app; when none takes it, the person sees the
// runtime's own line (ACT-020, RT-021).
func (r *graphRunner) failed(x *run, graph *graphModel, end pathEnd) {
	e, plugin := end.err, r.pluginOf(x)
	where := map[string]string{"graph": graph.id, "step": end.step}
	if plugin != nil {
		where["plugin"] = plugin.key
	}
	if x.page != nil {
		where["route"] = x.page.model.route
	}
	r.session.report(e.report(where))
	if r.mode != modeSession {
		return
	}
	next := &handledFailure{failure: e, page: x.page, plugin: plugin}
	if x.handles != nil {
		next = x.handles
		next.owner++
	}
	r.route(next)
}

func (r *graphRunner) route(h *handledFailure) {
	for ; h.owner < ownerNone; h.owner++ {
		o, ok := r.errorOwner(h)
		if !ok {
			continue
		}
		for _, t := range o.triggers {
			if t.kind != fbs.TriggerKindError || t.handler == nil {
				continue
			}
			p := pending{handler: t.handler, env: o.env, page: o.page, event: h.failure.value(), trigger: triggerError, handles: h}
			if r.now([]pending{p}) > 0 {
				return
			}
			break
		}
	}
	r.session.addNotice(r.session.runtimeText(h.failure.kind), false)
}

func (r *graphRunner) errorOwner(h *handledFailure) (triggerOwner, bool) {
	switch h.owner {
	case ownerPage:
		if h.page == nil || !r.present(h.page) {
			return triggerOwner{}, false
		}
		return pageOwner(h.page), true
	case ownerPlugin:
		if h.plugin == nil || r.session.plugins[h.plugin.id] == nil {
			return triggerOwner{}, false
		}
		return r.pluginOwner(h.plugin), true
	default:
		return r.appOwner(), true
	}
}

// pluginOf is the plugin a run belongs to, nil for the app.
func (r *graphRunner) pluginOf(x *run) *pluginModel {
	if x.page != nil {
		return x.page.model.plugin
	}
	if x.env.plugin == nil {
		return nil
	}
	return r.session.pluginOfScope(x.env.plugin)
}
