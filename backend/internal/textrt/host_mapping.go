// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// The kinds of a step's error, as PluxErrorKind names them.
const (
	kindNetwork    = "network"
	kindHTTP       = "http"
	kindTimeout    = "timeout"
	kindValidation = "validation"
	kindFunction   = "function"
	kindPermission = "permission"
	kindCancelled  = "cancelled"
	kindCustom     = "custom"
)

// The details an error of a handler carries for the page that reads it: its
// kind, the HTTP status, and for a business error of a function its code and
// the key of its message (FN-022).
const (
	detailKind       = "kind"
	detailStatus     = "status"
	detailCode       = "code"
	detailMessageKey = "messageKey"
)

// stepError is the error of a step with the kind a device gives it. What it
// says never holds a value.
func stepError(kind string, code plxerr.Code, format string, args ...any) error {
	return &plxerr.Error{Code: code, Message: fmt.Sprintf(format, args...), Details: map[string]string{detailKind: kind}}
}

func invalidInput(format string, args ...any) error {
	return stepError(kindValidation, plxerr.ActionValueInvalid, format, args...)
}

func errMapping(format string, args ...any) error {
	return stepError(kindValidation, plxerr.DataMappingFailed, format, args...)
}

// hostError turns an error of the host into that of a step. Its text is
// dropped: it may repeat what an upstream or the person said.
func hostError(what string, err error, otherwise plxerr.Code, kind string) error {
	var e *plxerr.Error
	switch {
	case errors.As(err, &e):
		out := &plxerr.Error{Code: e.Code, Message: what + " was refused", Details: map[string]string{detailKind: hostKind(e)}}
		for _, k := range []string{detailStatus, detailCode, detailMessageKey} {
			if v := e.Details[k]; v != "" {
				out.Details[k] = v
			}
		}
		return out
	case errors.Is(err, context.DeadlineExceeded):
		return stepError(kindTimeout, plxerr.DataRequestTimeout, "%s took too long", what)
	case errors.Is(err, context.Canceled):
		return stepError(kindCancelled, plxerr.ActionCancelled, "%s was stopped", what)
	default:
		return stepError(kind, otherwise, "%s failed", what)
	}
}

// hostKind is the kind a device gives an error of the server.
func hostKind(e *plxerr.Error) string {
	if k := e.Details[detailKind]; k != "" {
		return k
	}
	switch e.Code {
	case plxerr.DataNetworkFailed, plxerr.GatewayUpstreamFailed, plxerr.LiveConfigUnavailable, plxerr.ConfigStoreUnavailable:
		return kindNetwork
	case plxerr.DataHTTPError, plxerr.DataUnauthorised, plxerr.GatewayRateLimited, plxerr.UserTokenInvalid:
		return kindHTTP
	case plxerr.DataRequestTimeout, plxerr.FunctionTimeout:
		return kindTimeout
	case plxerr.DataSizeExceeded, plxerr.DataMappingFailed, plxerr.DBKeyConflict, plxerr.DBLimitExceeded, plxerr.DBRecordInvalid, plxerr.UserDataQuotaExceeded:
		return kindValidation
	case plxerr.FunctionCancelled:
		return kindCancelled
	case plxerr.DirectDataSourceRefused, plxerr.SCASignatureInvalid, plxerr.SCAChallengeInvalid, plxerr.SCADynamicLinkingMismatch,
		plxerr.TransactionRequiresGateway, plxerr.BoundLocationSetByDevice, plxerr.BoundValueChanged, plxerr.FunctionCapabilityDenied,
		plxerr.USSDApprovalInvalid, plxerr.SMSNotAllowed, plxerr.RiskLimitExceeded:
		return kindPermission
	default:
		return kindCustom
	}
}

// hasCode reports whether an error has a Plux code.
func hasCode(err error, code plxerr.Code) bool { return errors.Is(err, plxerr.Sentinel(code)) }

// errorValue is what `data.<name>.error` holds, a PluxActionError.
func errorValue(err error) pxl.Map {
	out := pxl.Map{"kind": kindCustom, "message": "the load failed", "code": nil, "status": nil}
	var e *plxerr.Error
	if !errors.As(err, &e) {
		return out
	}
	out["message"] = e.Message
	if k := e.Details[detailKind]; k != "" {
		out["kind"] = k
	}
	if c := e.Details[detailCode]; c != "" {
		out["code"] = c
	}
	if n, err := strconv.ParseInt(e.Details[detailStatus], 10, 64); err == nil {
		out["status"] = n
	}
	if k := e.Details[detailMessageKey]; k != "" {
		out[detailMessageKey] = k
	}
	return out
}

// readJSON decodes one JSON document and keeps its numbers as written.
func readJSON(data []byte) (any, bool) {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		return nil, false
	}
	_, err := dec.Token()
	return v, errors.Is(err, io.EOF)
}

// decodeNumbers decodes JSON this package has written: numbers stay as
// written, and an unknown field is an error.
func decodeNumbers(data []byte, v any) error {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	dec.DisallowUnknownFields()
	if err := dec.Decode(v); err != nil {
		return fmt.Errorf("textrt: decode: %w", err)
	}
	return nil
}

// writeJSON encodes the JSON form of a value, the keys sorted.
func writeJSON(v pxl.Value) ([]byte, error) {
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(jsonOf(v)); err != nil {
		return nil, invalidInput("a value has no JSON form")
	}
	return bytes.TrimSuffix(b.Bytes(), []byte("\n")), nil
}

// untypedJSON gives JSON whose type is not known as a value: whole numbers
// are ints, as on a device.
func untypedJSON(v any) pxl.Value {
	switch x := v.(type) {
	case json.Number:
		if n, err := strconv.ParseInt(x.String(), 10, 64); err == nil {
			return n
		}
		f, err := x.Float64()
		if err != nil {
			return nil
		}
		return f
	case []any:
		out := make(pxl.List, len(x))
		for i, e := range x {
			out[i] = untypedJSON(e)
		}
		return out
	case map[string]any:
		out := make(pxl.Map, len(x))
		for k, e := range x {
			out[k] = untypedJSON(e)
		}
		return out
	default:
		return v
	}
}

// selectJSON follows a selector (DAT-004): names select the fields of an
// object, numbers the items of a list.
func selectJSON(v any, selector string) (any, error) {
	if selector == "" {
		return v, nil
	}
	for _, part := range strings.Split(selector, ".") {
		index, notIndex := strconv.Atoi(part)
		obj, isObj := v.(map[string]any)
		list, isList := v.([]any)
		field, has := obj[part]
		switch {
		case isObj && notIndex != nil && has:
			v = field
		case isList && notIndex == nil && index >= 0 && index < len(list):
			v = list[index]
		default:
			return nil, errMapping("the response has nothing at %s", selector)
		}
	}
	return v, nil
}

// mapJSON reads a response as a value of a type. Unlike a document, it may
// hold fields the type does not declare: APIs grow. at names the place in an
// error, which never shows the value.
func mapJSON(t *pxl.Type, v any, at string) (pxl.Value, error) {
	return mapping{}.value(t, v, at)
}

// mapping reads responses of one server.
type mapping struct {
	// minorUnits says that it counts money in the smallest unit (DAT-005).
	minorUnits bool
}

func (m mapping) value(t *pxl.Type, v any, at string) (pxl.Value, error) {
	if t == nil {
		return untypedJSON(v), nil
	}
	if v == nil {
		if t.Nullable() || t.Kind() == pxl.KindNull {
			return nil, nil
		}
		return nil, errMapping("%s is null, expected %s", at, t)
	}
	switch t.Kind() {
	case pxl.KindList:
		if list, ok := v.([]any); ok {
			return m.list(t, list, at)
		}
	case pxl.KindMap:
		if obj, ok := v.(map[string]any); ok {
			return m.entries(t, obj, at)
		}
	case pxl.KindObject:
		if obj, ok := v.(map[string]any); ok {
			return m.object(t, obj, at)
		}
	default:
		if m.minorUnits && t.Kind() == pxl.KindMoney {
			if out, ok := pxl.MoneyFromMinorUnits(v); ok {
				return out, nil
			}
			break
		}
		if out, err := pxl.FromJSON(t, scalarForm(t, v)); err == nil {
			return out, nil
		}
	}
	return nil, errMapping("%s is not a %s", at, t)
}

func (m mapping) list(t *pxl.Type, list []any, at string) (pxl.Value, error) {
	out := make(pxl.List, len(list))
	for i, e := range list {
		x, err := m.value(t.Elem(), e, at+"."+strconv.Itoa(i))
		if err != nil {
			return nil, err
		}
		out[i] = x
	}
	return out, nil
}

func (m mapping) entries(t *pxl.Type, obj map[string]any, at string) (pxl.Value, error) {
	out := make(pxl.Map, len(obj))
	for k, e := range obj {
		// The key of a map is data, so the place does not name it.
		x, err := m.value(t.Elem(), e, at+".*")
		if err != nil {
			return nil, err
		}
		out[k] = x
	}
	return out, nil
}

func (m mapping) object(t *pxl.Type, obj map[string]any, at string) (pxl.Value, error) {
	n := t.Named()
	out := make(pxl.Map, len(n.Fields))
	for _, f := range n.FieldOrder {
		x, err := m.value(n.Fields[f], obj[f], at+"."+f)
		if err != nil {
			return nil, err
		}
		out[f] = x
	}
	return out, nil
}

// scalarForm accepts the forms a response may have beside the document
// model's: 3.0 for an int, a whole number for a decimal, and an amount with
// more fields than the two of money.
func scalarForm(t *pxl.Type, v any) any {
	switch x := v.(type) {
	case json.Number:
		switch t.Kind() {
		case pxl.KindDecimal:
			if _, err := strconv.ParseInt(x.String(), 10, 64); err == nil {
				return x.String()
			}
		case pxl.KindInt:
			const exact = 1 << 53 // Beyond it a double is not every whole number.
			if _, err := x.Int64(); err == nil {
				return v
			}
			if f, err := x.Float64(); err == nil && f == math.Trunc(f) && math.Abs(f) <= exact {
				return json.Number(strconv.FormatInt(int64(f), 10))
			}
		default:
		}
	case map[string]any:
		if t.Kind() == pxl.KindMoney {
			return map[string]any{"amount": x["amount"], "currency": x["currency"]}
		}
	}
	return v
}

// typeOf resolves the type expression a source's configuration names.
func (o *ownerModel) typeOf(expr string) (*pxl.Type, error) {
	if o.types != nil {
		if t, err := o.types.ParseType(expr); err == nil {
			return t, nil
		}
	}
	return nil, errMapping("the type %s is not known", expr)
}

// sensitiveFields finds the fields tagged sensitive in the object types of a
// bundle (SCH-012).
func (t table) sensitiveFields(s *fbs.Schemas) map[string]map[string]bool {
	out := map[string]map[string]bool{}
	for _, d := range items(s.TypesLength(), s.Types) {
		for _, f := range items(d.FieldsLength(), d.Fields) {
			if !f.Sensitive() {
				continue
			}
			name := t.str(d.Name())
			if out[name] == nil {
				out[name] = map[string]bool{}
			}
			out[name][t.str(f.Name())] = true
		}
	}
	return out
}

// sensitiveType says whether what is at a path in a value of a type is
// sensitive or holds something that is.
func (s *Session) sensitiveType(o *ownerModel, t *pxl.Type, path []string) bool {
	return s.sensitiveIn(o, t, path, map[string]bool{})
}

func (s *Session) sensitiveIn(o *ownerModel, t *pxl.Type, path []string, seen map[string]bool) bool {
	for t != nil && (t.Kind() == pxl.KindList || t.Kind() == pxl.KindMap) {
		if t.Kind() == pxl.KindMap && len(path) > 0 {
			path = path[1:]
		}
		t = t.Elem()
	}
	if t == nil || t.Kind() != pxl.KindObject {
		return false
	}
	n := t.Named()
	tagged := o.sensitiveFields[n.Name]
	if tagged == nil {
		tagged = s.rel.app.sensitiveFields[n.Name]
	}
	if len(path) > 0 {
		return tagged[path[0]] || s.sensitiveIn(o, n.Fields[path[0]], path[1:], seen)
	}
	if len(tagged) > 0 {
		return true
	}
	if seen[n.Name] {
		return false
	}
	seen[n.Name] = true
	for _, f := range n.Fields {
		if s.sensitiveIn(o, f, nil, seen) {
			return true
		}
	}
	return false
}

// sensitiveData says whether a path under `data` shows a value of a source
// whose type is sensitive there.
func (e evalEnv) sensitiveData(path []string) bool {
	for _, sc := range []*scopeState{e.page, e.plugin, e.app} {
		if sc == nil {
			continue
		}
		for _, src := range sc.decl.sources {
			switch {
			case len(path) == 0:
				if sc.derived[derivedData(src.name)] || e.session.sensitiveType(sc.env.owner, src.typ, nil) {
					return true
				}
			case src.name == path[0]:
				if len(path) > 1 && path[1] != "value" {
					return false
				}
				return sc.derived[derivedData(src.name)] || e.session.sensitiveType(sc.env.owner, src.typ, path[min(len(path), 2):]) //nolint:mnd // The source and `value`.
			}
		}
	}
	return false
}
