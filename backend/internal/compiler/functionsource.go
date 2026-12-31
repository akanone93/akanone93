// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"encoding/json"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// functionSourceFeature is required by a bundle with a data source that a
// Plux Function answers (DAT-001, ADR-0156): an older runtime loads none.
const functionSourceFeature = "data.function"

// functionSourceRuntimes lists the runtime each revision of
// functionSourceFeature first shipped in.
var functionSourceRuntimes = []string{"0.7.0"}

// functionSourceConfig is the configuration of a data source of kind
// `function`: the function, its input and how its output is read, as a REST
// source reads a response.
type functionSourceConfig struct {
	Function     string                     `json:"function"`
	Params       map[string]json.RawMessage `json:"params"`
	Select       string                     `json:"select"`
	ResponseType string                     `json:"responseType"`
	Transform    json.RawMessage            `json:"transform"`
	Cache        *cacheConfig               `json:"cache"`
	Mocks        *mockConfig                `json:"mocks"`
}

// mapping is the part a REST source's configuration has too.
func (c *functionSourceConfig) mapping() *dataConfig {
	return &dataConfig{
		Params: c.Params, Select: c.Select, ResponseType: c.ResponseType, Transform: c.Transform, Cache: c.Cache, Mocks: c.Mocks,
	}
}

func functionSourceConfigOf(s *schema.DataSource) (*functionSourceConfig, error) {
	if len(s.Config) == 0 {
		return nil, errNoConfig
	}
	var c functionSourceConfig
	dec := json.NewDecoder(bytes.NewReader(s.Config))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&c); err != nil {
		return nil, err //nolint:wrapcheck // reported at the configuration
	}
	return &c, nil
}

// checkFunctionSource validates a source that a function answers and returns
// its configuration as the bundle carries it. The plugin holds a grant for
// the function (FN-012), and the function asks nobody to confirm: a source
// loads by itself, whenever a page shows it.
func (u *unit) checkFunctionSource(pl *plugin, s *schema.DataSource, file, ptr string, sc *scope) *value {
	cptr := ptr + "/config"
	bad := func(at, format string, args ...any) {
		u.report(plxerr.DataSourceConfigInvalid, file, at, format, args...)
	}
	c, err := functionSourceConfigOf(s)
	if err != nil {
		bad(cptr, "function source %q: %v", s.Name, err)
		return nil
	}
	u.useRevision(functionSourceFeature, functionSourceRuntimes, 1, vctx{file: file, ptr: ptr, pl: pl})
	u.checkSourceFunction(pl, s, c, vctx{file: file, ptr: cptr, scope: sc, pl: pl})
	te, _ := parseTypeExpr(s.Type)
	m := c.mapping()
	u.checkSelector(m.Select, file, cptr+"/select")
	u.checkMapping(pl, m, te, file, cptr, sc)
	u.checkCache(m.Cache, file, cptr+"/cache")
	u.checkMocks(pl, m.Mocks, te, file, cptr+"/mocks")
	for _, k := range sortedKeys(c.Params) {
		if sc == nil && hasExpr(c.Params[k]) {
			bad(cptr+plxerr.Pointer("params", k), "only literals are allowed here")
		}
	}
	return u.encodeDataConfig(s, file, ptr, sc, nil)
}

// checkSourceFunction checks the function a source names and its input.
func (u *unit) checkSourceFunction(pl *plugin, s *schema.DataSource, c *functionSourceConfig, cx vctx) {
	at := cx.ptr + "/function"
	switch {
	case pl == nil:
		u.report(plxerr.DataSourceConfigInvalid, cx.file, at,
			"the app holds no grant for a function: declare source %q in the plugin that does", s.Name)
		return
	case c.Function == "":
		u.report(plxerr.DataSourceConfigInvalid, cx.file, at, "function source %q names its function in config.function", s.Name)
		return
	}
	grant := grantOf(pl, c.Function)
	if grant == nil {
		u.report(plxerr.FunctionReferenceUnresolved, cx.file, at, "function %q is not granted by the plugin's capabilities.functions", c.Function)
		return
	}
	if u.opts.Functions == nil {
		return
	}
	info := u.functionInfo(grant)
	if info == nil {
		u.report(plxerr.FunctionReferenceUnresolved, cx.file, at, "function %q is unknown to the app's function catalogue", grant.Function)
		return
	}
	if info.RequiresSCA {
		u.report(plxerr.DataSourceConfigInvalid, cx.file, at,
			"function %q asks the person to confirm each call; a data source loads by itself, so call it with invokeFunction", grant.Function)
	}
	if len(info.InputSchema) > 0 {
		input := make(map[string]any, len(c.Params))
		for k, raw := range c.Params {
			input[k], _ = decodeJSON(raw)
		}
		in := cx.at("params")
		in.code = plxerr.FunctionTypeMismatch
		u.matchFunctionValue(in, input, parseFnSchema(info.InputSchema))
	}
}
