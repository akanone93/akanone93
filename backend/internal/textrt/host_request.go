// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"net/url"
	"regexp"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// The methods and statuses this file tells apart. The package has no HTTP
// client, so it does not depend on net/http (CHN-028).
const (
	methodGet    = "GET"
	methodPost   = "POST"
	methodDelete = "DELETE"

	statusOK           = 200
	statusAfterOK      = 300
	statusUnauthorised = 401
)

// placeholder is a parameter in the path of a source.
var placeholder = regexp.MustCompile(`\{([A-Za-z_][A-Za-z0-9_]*)\}`)

// request is one request of a source before it is sent.
type request struct {
	source    *sourceSpec
	operation string
	requestSpec
	values pxl.Map
	// plugin is the key of the plugin that asks.
	plugin string
	// key and approval belong to an operation that changes something.
	key      string
	approval *Approval
}

func (r *request) name() string {
	if r.operation == "" {
		return "source " + r.source.model.name
	}
	return r.source.model.name + "." + r.operation
}

func (r *request) graphql() bool { return r.source.model.kind == fbs.DataSourceKindGraphql }

// body splits the values as a device does: the placeholders of the path take
// theirs, and the rest goes into the query of a GET or DELETE and into the
// JSON body of every other method. The path names no origin: that of the API
// is on the server (SEC-031).
func (r *request) body() (method, path string, body pxl.Value, err error) {
	if r.graphql() {
		return methodPost, r.path, pxl.Map{"query": r.query, "variables": r.values}, nil
	}
	path, rest, err := r.fillPath()
	if err != nil {
		return "", "", nil, err
	}
	if r.method != methodGet && r.method != methodDelete {
		if len(rest) > 0 {
			body = rest
		}
		return r.method, path, body, nil
	}
	query, err := queryOf(rest)
	if err != nil {
		return "", "", nil, err
	}
	if len(query) > 0 {
		path += "?" + query.Encode()
	}
	return r.method, path, nil, nil
}

func (r *request) fillPath() (string, pxl.Map, error) {
	rest := make(pxl.Map, len(r.values))
	for k, v := range r.values {
		rest[k] = v
	}
	var failed error
	path := placeholder.ReplaceAllStringFunc(r.path, func(m string) string {
		name := m[1 : len(m)-1]
		text, err := jsonText(rest[name])
		// A dot segment would change which resource the path names.
		if err != nil || rest[name] == nil || text == "." || text == ".." {
			failed = invalidInput("path parameter %s of %s has no value", name, r.name())
			return ""
		}
		delete(rest, name)
		return strings.ReplaceAll(url.QueryEscape(text), "+", "%20")
	})
	return path, rest, failed
}

// queryOf writes values as a query. Null is left out and a list repeats its
// name.
func queryOf(values pxl.Map) (url.Values, error) {
	out := url.Values{}
	for name, v := range values {
		if v == nil {
			continue
		}
		list, ok := v.(pxl.List)
		if !ok {
			list = pxl.List{v}
		}
		for _, x := range list {
			text, err := jsonText(x)
			if err != nil {
				return nil, err
			}
			out.Add(name, text)
		}
	}
	return out, nil
}

// jsonText writes a value for a URL: a text as it is, anything else as JSON.
func jsonText(v pxl.Value) (string, error) {
	switch x := jsonOf(v).(type) {
	case string:
		return x, nil
	case nil:
		return "null", nil
	default:
		data, err := writeJSON(v)
		return string(data), err
	}
}

// header gives the headers of a request: the source's, then the operation's.
// Their names are in lower case, so that one replaces the other.
func (r *request) header(hasBody bool) map[string]string {
	out := map[string]string{"accept": "application/json"}
	if hasBody {
		out["content-type"] = "application/json"
	}
	for _, from := range []map[string]string{r.source.headers, r.headers} {
		for k, v := range from {
			out[strings.ToLower(k)] = v
		}
	}
	return out
}

// send sends a request through the gateway and gives the JSON of the answer,
// GraphQL's `data`.
func (s *Session) send(ctx context.Context, r *request) (any, error) {
	if r.auth && !s.authenticated {
		return nil, unauthorised(r)
	}
	if r.source.minorUnits {
		values, ok := pxl.WithMinorUnits(r.values).(pxl.Map)
		if !ok {
			return nil, invalidInput("an amount of %s has more places than its currency", r.name())
		}
		r.values = values
	}
	method, path, body, err := r.body()
	if err != nil {
		return nil, err
	}
	call := Call{
		Plugin: r.plugin, DataSource: r.source.model.name, Operation: r.operation, Method: method, Path: path,
		Header: r.header(body != nil), IdempotencyKey: r.key, Approval: r.approval,
	}
	if body != nil {
		if call.Body, err = writeJSON(body); err != nil {
			return nil, err
		}
		if limit := s.rel.limits.Get(limits.DataRequestSize); int64(len(call.Body)) > limit {
			return nil, stepError(kindValidation, plxerr.DataSizeExceeded, "the request of %s has %d bytes, %s allows %d", r.name(), len(call.Body), limits.DataRequestSize, limit)
		}
	}
	began := s.host.Now()
	s.changing = s.changing || r.key != ""
	res, err := s.host.Call(ctx, call)
	if err != nil {
		s.tellCall(ctx, r, res, began, false)
		return nil, hostError(r.name(), err, plxerr.DataNetworkFailed, kindNetwork)
	}
	out, err := s.answerOf(r, res)
	s.tellCall(ctx, r, res, began, err == nil)
	return out, err
}

// unauthorised is the failure of a request that needs the person's token.
func unauthorised(r *request) error {
	return withStatus(stepError(kindHTTP, plxerr.DataUnauthorised, "%s needs a person who is signed in", r.name()), statusUnauthorised)
}

func withStatus(err error, status int) error {
	if e, ok := err.(*plxerr.Error); ok { //nolint:errorlint // The error was made here and wraps nothing.
		return e.WithDetail(detailStatus, strconv.Itoa(status))
	}
	return err
}

// answerOf reads the answer of an upstream. An error status is a failure
// that says the status and nothing of the body.
func (s *Session) answerOf(r *request, res Response) (any, error) {
	if limit := s.rel.limits.Get(limits.DataResponseSize); int64(len(res.Body)) > limit {
		return nil, stepError(kindValidation, plxerr.DataSizeExceeded, "the response of %s has %d bytes, %s allows %d", r.name(), len(res.Body), limits.DataResponseSize, limit)
	}
	switch {
	case res.Status == statusUnauthorised && r.auth:
		return nil, unauthorised(r)
	case res.Status < statusOK || res.Status >= statusAfterOK:
		return nil, withStatus(stepError(kindHTTP, plxerr.DataHTTPError, "%s was answered with %d", r.name(), res.Status), res.Status)
	}
	var v any
	if len(res.Body) > 0 {
		var ok bool
		if v, ok = readJSON(res.Body); !ok {
			return nil, errMapping("the response of %s is not JSON", r.name())
		}
	}
	if !r.graphql() {
		return v, nil
	}
	obj, ok := v.(map[string]any)
	if !ok {
		return nil, errMapping("the GraphQL response of %s is malformed", r.name())
	}
	if errs, _ := obj["errors"].([]any); obj["data"] == nil && len(errs) > 0 {
		// Their messages may repeat what the person typed: only the count is
		// said.
		return nil, stepError(kindHTTP, plxerr.DataGraphQLError, "the GraphQL request of %s failed with %d error(s)", r.name(), len(errs))
	}
	return obj["data"], nil
}
