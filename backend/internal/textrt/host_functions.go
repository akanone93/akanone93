// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// hostHandlers are the actions that reach the host, by name. The runner adds
// its own, and the executor joins both in Session.handlers.
func hostHandlers() map[string]actionHandler {
	return map[string]actionHandler{
		"apiCall":         {run: runAPICall, answered: answerAPICall},
		"refreshData":     {run: runRefreshData},
		"invokeFunction":  {run: runInvokeFunction},
		"readConfig":      {run: runReadConfig},
		"kvGet":           {run: runKVGet},
		"kvSet":           {run: runKVSet},
		"kvRemove":        {run: runKVRemove},
		"dbInsert":        {run: runDBInsert},
		"dbUpdate":        {run: runDBUpdate},
		"dbUpsert":        {run: runDBUpsert},
		"dbDelete":        {run: runDBDelete},
		"dbQuery":         {run: runDBQuery},
		"biometricAuth":   {run: runBiometricAuth, answered: answerBiometricAuth},
		"signTransaction": {run: runSignTransaction, answered: answerSignTransaction},
		"sendSms":         {run: runSendSMS},
		"openUrl":         {run: runOpenURL},
		"share":           {run: runShare},
		"copyToClipboard": {run: runCopyToClipboard},
		// Not an action of a document: the way to the app a page offers when
		// it cannot be shown here (CHN-008).
		"sendAppLink": {run: runSendAppLink},
		// Nor is this one: it tells the host's side of a logout.
		"logout.host": {run: runLogoutHost},
	}
}

// functionGrant is the grant a plugin has for a function; without one the
// call is refused here, before it leaves the session (FN-012). The grant
// holds the version the release pins (FN-006).
func (s *Session) functionGrant(plugin, function string) (functionModel, error) {
	p, ok := s.rel.plugin(plugin)
	i := -1
	if ok {
		i = slices.IndexFunc(p.functions, func(f functionModel) bool { return f.function == function })
	}
	if i < 0 {
		return functionModel{}, stepError(kindPermission, plxerr.FunctionCapabilityDenied, "the plugin has no grant for function %s", function)
	}
	f := p.functions[i]
	switch {
	case f.attested:
		return f, stepError(kindPermission, plxerr.AssuranceInsufficient, "function %s requires an attested device", function)
	case f.sca:
		// An invocation carries no approval, so nothing would bind the PIN to
		// what the function does.
		return f, stepError(kindPermission, plxerr.ChannelElementRefused, "function %s requires a confirmed transaction, which a text channel gives to data sources only", function)
	}
	return f, nil
}

// invoke runs a function, wherever a device would run it, and gives its
// output as JSON.
func (s *Session) invoke(ctx context.Context, plugin, function string, input any, key string) (any, error) {
	f, err := s.functionGrant(plugin, function)
	if err != nil {
		return nil, err
	}
	if s.killed(controldoc.ScopeFunction, function) {
		return nil, stepError(kindCustom, plxerr.FunctionSwitchedOff, "the function %s is switched off", function)
	}
	data, err := json.Marshal(input)
	if err != nil {
		return nil, stepError(kindValidation, plxerr.FunctionInputInvalid, "the input of function %s has no JSON form", function)
	}
	if limit := s.rel.limits.Get(limits.FunctionInputSize); int64(len(data)) > limit {
		return nil, stepError(kindValidation, plxerr.FunctionInputTooLarge, "the input of function %s has %d bytes, %s allows %d", function, len(data), limits.FunctionInputSize, limit)
	}
	s.changing = s.changing || key != ""
	out, err := s.host.Invoke(ctx, Invocation{Plugin: plugin, Function: function, Version: f.version, Input: data, IdempotencyKey: key})
	if err != nil {
		return nil, functionError(function, err)
	}
	if limit := s.rel.limits.Get(limits.FunctionOutputSize); int64(len(out)) > limit {
		return nil, stepError(kindFunction, plxerr.FunctionOutputTooLarge, "the output of function %s has %d bytes, %s allows %d", function, len(out), limits.FunctionOutputSize, limit)
	}
	v, ok := readJSON(out)
	if !ok {
		return nil, stepError(kindFunction, plxerr.FunctionOutputInvalid, "the output of function %s is not JSON", function)
	}
	return v, nil
}

// functionError is hostError with the kind `function` for what a function
// did wrong itself (FN-022).
func functionError(function string, err error) error {
	out := hostError("function "+function, err, plxerr.FunctionTrapped, kindFunction)
	var e *plxerr.Error
	if errors.As(out, &e) && e.Details[detailKind] == kindCustom {
		return e.WithDetail(detailKind, kindFunction)
	}
	return out
}

// runInvokeFunction calls a function of the plugin (FN-020).
func runInvokeFunction(ctx context.Context, c *actionCall) (actionResult, error) {
	name, err := c.text("function")
	if err != nil {
		return actionResult{}, err
	}
	out, err := c.session.invoke(ctx, c.pluginKey(), name, jsonOf(c.input["input"]), c.key)
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{output: untypedJSON(out), sensitive: c.anySensitive()}, nil
}

// invokeForSource loads a function source with its params as the input. A
// load changes nothing, so it has no idempotency key.
func (s *Session) invokeForSource(ctx context.Context, spec *sourceSpec, values pxl.Map) (any, error) {
	if spec.function == "" {
		return nil, stepError(kindCustom, plxerr.DataSourceUnavailable, "source %s names no function", spec.model.name)
	}
	return s.invoke(ctx, spec.owner.key, spec.function, jsonOf(values), "")
}

// ConfigHost is a Host that also reads the live values of the environment
// (DAT-090). readConfig fails closed on a host that does not.
type ConfigHost interface {
	// ReadConfig returns the value of a key as it is on the server now.
	ReadConfig(ctx context.Context, key string) (ConfigValue, error)
}

// ConfigValue is a live value: its type as ConfigValueType names it and its
// JSON form, a decimal being a string.
type ConfigValue struct {
	Type  string
	Value json.RawMessage
}

// runReadConfig reads a live value. It has the type the step names, or the
// step fails (DAT-097).
func runReadConfig(ctx context.Context, c *actionCall) (actionResult, error) {
	key, err := c.text("key")
	if err != nil {
		return actionResult{}, err
	}
	want, err := configType(c.input["type"])
	if err != nil {
		return actionResult{}, err
	}
	h, ok := c.session.host.(ConfigHost)
	if !ok {
		return actionResult{}, stepError(kindNetwork, plxerr.LiveConfigUnavailable, "readConfig: live values cannot be read here")
	}
	got, err := h.ReadConfig(ctx, key)
	if err != nil {
		return actionResult{}, hostError("readConfig", err, plxerr.LiveConfigUnavailable, kindNetwork)
	}
	v, ok := got.typed()
	if !ok || (want != "" && want != got.Type) {
		return actionResult{}, stepError(kindValidation, plxerr.LiveConfigTypeMismatch, "readConfig: the value of %s does not have the type of the step", key)
	}
	return actionResult{output: v}, nil
}

// configType reads the `type` input: a name, or the permanent ID of a value
// of the registry's enum.
func configType(v pxl.Value) (string, error) {
	if v == nil {
		return "", nil
	}
	for _, e := range registry.Enums() {
		if e.Name != "ConfigValueType" {
			continue
		}
		for _, x := range e.Values {
			if v == x.Name || v == int64(x.ID) {
				return x.Name, nil
			}
		}
	}
	return "", invalidInput("readConfig: type is not a type of a value")
}

func (c ConfigValue) typed() (pxl.Value, bool) {
	raw, ok := readJSON(c.Value)
	if !ok {
		return nil, false
	}
	switch x := raw.(type) {
	case string:
		if c.Type == "decimal" {
			d, err := decimal.Parse(x)
			return d, err == nil
		}
		return x, c.Type == "string"
	case bool:
		return x, c.Type == "bool"
	case json.Number:
		n, err := x.Int64()
		return n, err == nil && c.Type == "int"
	default:
		return nil, false
	}
}
