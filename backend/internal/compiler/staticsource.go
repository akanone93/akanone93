// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"encoding/json"
	"strconv"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// staticConfig is the configuration of a `static` data source: its data,
// a literal of the source's type that the bundle carries (DAT-001, build
// log row 360). The mock stays a design-time fixture (DAT-080).
type staticConfig struct {
	Value json.RawMessage `json:"value"`
}

// checkStaticSource validates a static source's configuration and
// returns it as the bundle carries it: the value, the assurance level the
// device holds the source to (SEC-007) and, in development bundles only,
// the mock as `mocks.success` (DAT-080).
func (u *unit) checkStaticSource(pl *plugin, s *schema.DataSource, file, ptr string) *value {
	cptr := ptr + "/config"
	bad := func(format string, args ...any) {
		u.report(plxerr.DataSourceConfigInvalid, file, cptr, format, args...)
	}
	if len(s.Config) == 0 {
		bad("static source %q has no config: its data is config.value", s.Name)
		return nil
	}
	var c staticConfig
	dec := json.NewDecoder(bytes.NewReader(s.Config))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&c); err != nil {
		bad("static source %q: %v", s.Name, err)
		return nil
	}
	if len(c.Value) == 0 {
		bad("static source %q needs config.value: a literal of its type %s", s.Name, s.Type)
		return nil
	}
	te, err := parseTypeExpr(s.Type)
	if err != nil {
		return nil // reported by typecheck
	}
	if u.checkRaw(literalCtx(pl, file, cptr+"/value"), c.Value, te) == nil {
		return nil
	}
	// The value travels as JSON, which the runtime maps to the source's
	// type as it maps a response (DAT-004).
	v, _ := decodeJSON(c.Value)
	obj := map[string]any{"value": v}
	if lvl := s.RequiresAssurance; lvl != "" && lvl != schema.AssuranceLevelAL0 {
		obj["requiresAssurance"] = string(lvl)
	}
	if mock, ok := decodeJSON(s.Mock); ok && len(s.Mock) > 0 && u.opts.Mode == Development {
		obj["mocks"] = map[string]any{"success": mock}
	}
	return u.infer(literalCtx(pl, file, cptr), obj)
}

// lintSources checks the data of static sources, which the bundle carries
// to devices as it carries a literal prop (PLX-1500, PLX-1502, SEC-107).
func (u *unit) lintSources() {
	u.lintStatic("app.json", u.appSources)
	for _, pl := range u.plugins {
		u.lintStatic(pl.file, pl.sources)
		for _, pg := range pl.pages {
			u.lintStatic(pg.file, pg.sources)
		}
	}
}

// lintStatic lints the static sources of one document; sources are in
// the document's order.
func (u *unit) lintStatic(file string, sources []*dataSource) {
	if !u.inFocus(file) {
		return
	}
	for i, d := range sources {
		if d.kind == fbs.DataSourceKindStatic && d.config != nil {
			v := valueAt(d.config, "value")
			u.lintValue(file, plxerr.Pointer("dataSources", strconv.Itoa(i), "config", "value"), v)
		}
	}
}

// valueAt returns the entry of a map value named key, or nil.
func valueAt(v *value, key string) *value {
	for _, e := range v.entries {
		if e.key == key {
			return e.value
		}
	}
	return nil
}
