// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// sourceSpec is the configuration of a data source (DAT-001), read as a
// device reads it. What concerns the cache and the outbox of a device has no
// part here: a text session asks for each value once.
type sourceSpec struct {
	model *sourceModel
	owner *ownerModel
	requestSpec
	params       []entryModel
	responseType string
	transform    *valueModel
	page         *pageSpec
	operations   map[string]*operationSpec
	direct       bool
	// minorUnits says that the server counts money in the smallest unit
	// (DAT-005).
	minorUnits bool
	// assured says that the source asks for a level of assurance above AL0,
	// which a text channel never has.
	assured     bool
	transaction *transactionMapping
	// confirmation is the general form of what a person confirms.
	confirmation *confirmationMapping
	static       pxl.Value
	database     *databaseSpec
	function     string
	// mock is the design-time value of a development bundle, which only a
	// MockHost shows (DAT-080).
	mock   pxl.Value
	mocked bool
	// reads are the paths the request reads, and waits the names of the
	// sources it or the transform reads.
	reads [][]string
	waits map[string]bool
	// off says that a kill switch turned the source off (CHN-024).
	off bool
}

// requestSpec is what a load and an operation have in common.
type requestSpec struct {
	method, path, query, selector string
	headers                       map[string]string
	auth                          bool
}

// operationSpec is an operation apiCall runs.
type operationSpec struct {
	requestSpec
	name, output string
	transfer     bool
}

// mutates says whether an operation changes data on the server.
func (o *operationSpec) mutates(kind fbs.DataSourceKind) bool {
	if kind == fbs.DataSourceKindGraphql {
		return strings.HasPrefix(strings.TrimSpace(o.query), "mutation")
	}
	return slices.Contains([]string{methodPost, "PUT", "PATCH", methodDelete}, o.method)
}

// pageStyle is how a source counts its pages (DAT-011).
type pageStyle string

const (
	pageByCursor pageStyle = "cursor"
	pageByNumber pageStyle = "page"
	pageByOffset pageStyle = "offset"
)

// pageSpec is a source's pagination.
type pageSpec struct {
	style                                  pageStyle
	size, first                            int64
	sizeParam, cursorParam, nextCursor     string
	numberParam, offsetParam, moreSelector string
}

// transactionMapping names the fields of an operation's input that a person
// confirms, as JSON Pointers (SEC-028).
type transactionMapping struct {
	amount, currency, payee, summary string
}

// databaseSpec is the query of a database source (DB-006).
type databaseSpec struct {
	collection, orderBy string
	filter              *recordFilter
	descending          bool
	limit               *int64
	offset              int64
}

// config reads the literal members of a configuration.
type config pxl.Map

func (c config) text(name string) string { s, _ := c[name].(string); return s }

func (c config) textOr(name, otherwise string) string {
	if s := c.text(name); s != "" {
		return s
	}
	return otherwise
}

func (c config) set(name string) bool { b, _ := c[name].(bool); return b }

func (c config) number(name string, otherwise int64) int64 {
	if n, ok := c[name].(int64); ok {
		return n
	}
	return otherwise
}

func (c config) object(name string) (config, bool) {
	m, ok := c[name].(pxl.Map)
	return config(m), ok
}

func (c config) texts(name string) map[string]string {
	m, _ := c.object(name)
	out := make(map[string]string, len(m))
	for k := range m {
		out[k] = m.text(k)
	}
	return out
}

func (c config) request(method string, auth bool) requestSpec {
	r := requestSpec{
		method: c.textOr("method", method), path: c.text("path"), query: c.text("query"), selector: c.text("select"),
		headers: c.texts("headers"), auth: auth,
	}
	if b, ok := c["auth"].(bool); ok {
		r.auth = b
	}
	return r
}

// readSource reads the configuration of a source.
func readSource(m *sourceModel, owner *ownerModel) *sourceSpec {
	s := &sourceSpec{model: m, owner: owner, operations: map[string]*operationSpec{}, waits: map[string]bool{}}
	c := config{}
	if m.config != nil {
		for _, e := range m.config.entries {
			switch e.name {
			case "params":
				s.params = e.value.entries
			case "transform":
				s.transform = e.value
			default:
				if e.value.isLiteral() {
					c[e.name] = e.value.value()
				}
			}
		}
	}
	s.requestSpec = c.request(methodGet, false)
	s.responseType, s.function, s.static = c.text("responseType"), c.text("function"), c["value"]
	s.direct = c.text("route") == "direct"
	s.minorUnits = c.text("money") == "minorUnits"
	if mocks, ok := c.object("mocks"); ok {
		s.mock, s.mocked = mocks["success"]
	}
	level := c.text("requiresAssurance")
	s.assured = level != "" && level != "AL0"
	if ops, ok := c.object("operations"); ok {
		for name := range ops {
			op, _ := ops.object(name)
			_, moves := op.object("transfer")
			s.operations[name] = &operationSpec{requestSpec: op.request(methodPost, s.auth), name: name, output: op.text("output"), transfer: moves}
		}
	}
	if t, ok := c.object("transaction"); ok {
		s.transaction = &transactionMapping{amount: t.text("amount"), currency: t.text("currency"), payee: t.text("payee"), summary: t.text("summary")}
	}
	if t, ok := c.object("confirmation"); ok {
		s.confirmation = readConfirmation(t)
	}
	if p, ok := c.object("pagination"); ok {
		s.page = &pageSpec{
			style: pageStyle(p.text("style")), size: p.number("pageSize", 0), first: p.number("firstPage", 1),
			sizeParam: p.text("sizeParam"), cursorParam: p.text("cursorParam"), nextCursor: p.text("nextCursor"),
			numberParam: p.text("pageParam"), offsetParam: p.text("offsetParam"), moreSelector: p.text("hasMore"),
		}
	}
	if m.kind == fbs.DataSourceKindDatabase {
		s.database = readQuery(c)
	}
	s.findReads()
	return s
}

func readQuery(c config) *databaseSpec {
	q := &databaseSpec{collection: c.text("collection"), orderBy: c.text("orderBy"), descending: c.set("descending"), offset: c.number("offset", 0)}
	if n, ok := c["limit"].(int64); ok {
		q.limit = &n
	}
	if f, ok := c["filter"]; ok && f != nil {
		q.filter = readFilter(f)
	}
	return q
}

// findReads lists what the parameters read. The clock is left out: it is no
// reason to load again.
func (s *sourceSpec) findReads() {
	for _, p := range s.params {
		eachRead(p.value, func(path []string) {
			if path[0] != pxl.NowRoot {
				s.reads = append(s.reads, path)
			}
			s.waitFor(path)
		})
	}
	eachRead(s.transform, s.waitFor)
}

func (s *sourceSpec) waitFor(path []string) {
	if path[0] == "data" && len(path) > 1 && path[1] != s.model.name {
		s.waits[path[1]] = true
	}
}

func eachRead(v *valueModel, f func(path []string)) {
	if v == nil {
		return
	}
	if v.program != nil {
		for _, r := range v.program.reads {
			f(r)
		}
	}
	for _, x := range v.items {
		eachRead(x, f)
	}
	for _, x := range v.entries {
		eachRead(x.value, f)
	}
}

// isStream says whether a source has no value to ask for, only messages.
func (s *sourceSpec) isStream() bool {
	switch s.model.kind {
	case fbs.DataSourceKindWebsocket, fbs.DataSourceKindSse:
		return true
	case fbs.DataSourceKindGraphql:
		return s.query == ""
	default:
		return false
	}
}

// allowed refuses what a source needs and a text channel does not have,
// before anything is sent.
func (s *sourceSpec) allowed() error {
	if s.isStream() {
		return stepError(kindCustom, plxerr.ChannelElementRefused, "source %s is a stream, which a text channel cannot show", s.model.name)
	}
	return s.reachable()
}

// reachable refuses a source whose API a text channel may not call. A
// GraphQL source that has only a subscription still has operations.
func (s *sourceSpec) reachable() error {
	switch {
	case s.off:
		return stepError(kindCustom, plxerr.DataSourceSwitchedOff, "the data source %s is switched off", s.model.name)
	case s.assured:
		return stepError(kindCustom, plxerr.AssuranceInsufficient, "source %s requires an assurance level that a text channel does not have", s.model.name)
	case s.direct:
		return stepError(kindPermission, plxerr.DirectDataSourceRefused, "source %s calls its API directly: a text channel uses the gateway only", s.model.name)
	default:
		return nil
	}
}
