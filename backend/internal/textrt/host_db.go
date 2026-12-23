// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"encoding/json"
	"maps"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// collectionModel is a declared collection of records (DB-004).
type collectionModel struct {
	id, key    string
	version    int64
	fields     []*collectionField
	primaryKey []string
	// migrations are in the order of the versions they start from.
	migrations []collectionMigration
}

type collectionField struct {
	name      string
	typ       *pxl.Type
	sensitive bool
}

// collectionMigration brings a record from one version to the next (DB-008).
type collectionMigration struct {
	from int64
	// rename gives the old name of a field by its new one.
	rename      map[string]string
	drop, reset []string
}

func (t table) collections(n int, get func(*fbs.Collection, int) bool) []*collectionModel {
	out := make([]*collectionModel, 0, n)
	for _, c := range items(n, get) {
		m := &collectionModel{id: idOf(c.Id(nil)), key: t.str(c.Key()), version: max(1, int64(c.Version()))}
		for _, p := range items(c.FieldsLength(), c.Fields) {
			m.fields = append(m.fields, &collectionField{name: t.str(p.Name()), typ: t.typ(p.Type()), sensitive: p.Sensitive()})
		}
		m.primaryKey = t.texts(c.PrimaryKeyLength(), c.PrimaryKey)
		for _, g := range items(c.MigrationsLength(), c.Migrations) {
			plan := collectionMigration{from: int64(g.From()), rename: map[string]string{}, drop: t.texts(g.DropLength(), g.Drop), reset: t.texts(g.ResetLength(), g.Reset)}
			for _, r := range items(g.RenameLength(), g.Rename) {
				plan.rename[t.str(r.To())] = t.str(r.From())
			}
			m.migrations = append(m.migrations, plan)
		}
		slices.SortStableFunc(m.migrations, func(a, b collectionMigration) int { return cmp.Compare(a.from, b.from) })
		out = append(out, m)
	}
	return out
}

func (t table) texts(n int, get func(int) uint32) []string {
	out := make([]string, n)
	for i := range n {
		out[i] = t.str(get(i))
	}
	return out
}

func (c *collectionModel) field(name string) *collectionField {
	for _, f := range c.fields {
		if f.name == name {
			return f
		}
	}
	return nil
}

// migrate brings a stored record to the current version. A device rewrites
// its whole database when a release is activated; here each record follows
// when it is read, and is written back with its next change.
func (c *collectionModel) migrate(row map[string]any, from int64) map[string]any {
	if from >= c.version {
		return row
	}
	row = maps.Clone(row)
	for _, m := range c.migrations {
		if m.from < from || m.from >= c.version {
			continue
		}
		moved := map[string]any{}
		for to, was := range m.rename {
			if v, ok := row[was]; ok {
				moved[to] = v
				delete(row, was)
			}
		}
		for _, name := range m.drop {
			delete(row, name)
		}
		maps.Copy(row, moved)
		for _, name := range m.reset {
			row[name] = nil
			if f := c.field(name); f != nil {
				row[name] = emptyOf(f.typ)
			}
		}
	}
	return row
}

// emptyOf is what a reset field starts from.
func emptyOf(t *pxl.Type) any {
	if t == nil || t.Nullable() {
		return nil
	}
	switch t.Kind() {
	case pxl.KindInt:
		return json.Number("0")
	case pxl.KindDouble:
		return json.Number("0.0")
	case pxl.KindBool:
		return false
	case pxl.KindString:
		return ""
	case pxl.KindList:
		return []any{}
	case pxl.KindMap:
		return map[string]any{}
	default:
		return nil
	}
}

// storedRow is a record in the store: its fields as JSON, and the version of
// the collection it was written for.
type storedRow struct {
	Version   int64          `json:"n"`
	Row       map[string]any `json:"r"`
	Sensitive bool           `json:"s,omitempty"`
}

// openCollection is a collection as a plugin uses it.
type openCollection struct {
	*collectionModel
	owner *ownerModel
	store *userStore
	set   limits.Set
	// name is the collection's in the store. It holds the ID and not the key,
	// so that a renamed collection keeps its records.
	name string
}

// errRecord, errQuery and errDBLimit are the errors of DB-006.
func errRecord(format string, args ...any) error {
	return stepError(kindValidation, plxerr.DBRecordInvalid, format, args...)
}

func errQuery(format string, args ...any) error {
	return stepError(kindValidation, plxerr.DBQueryInvalid, format, args...)
}

func (o *openCollection) errLimit(k limits.Key) error {
	return stepError(kindValidation, plxerr.DBLimitExceeded, "collection %s is limited by %s = %d", o.key, k, o.set.Get(k))
}

// openCollection finds a collection: the plugin's own first, then one the
// app shares with every plugin (DB-005).
func (s *Session) openCollection(plugin *ownerModel, key, what string) (*openCollection, error) {
	owners := []*ownerModel{&s.rel.app.ownerModel}
	if plugin != nil && plugin.key != "" {
		owners = []*ownerModel{plugin, &s.rel.app.ownerModel}
	}
	for _, owner := range owners {
		for _, c := range owner.collections {
			if c.key != key {
				continue
			}
			st, err := s.userStore(what)
			if err != nil {
				return nil, err
			}
			return &openCollection{collectionModel: c, owner: owner, store: st, set: s.rel.limits, name: namespace(owner.key) + "/" + c.id}, nil
		}
	}
	return nil, stepError(kindPermission, plxerr.DBCollectionUnknown, "%s: no collection %q is declared for this plugin or the app", what, key)
}

func (c *actionCall) owner() *ownerModel {
	if c.plugin == nil {
		return &c.session.rel.app.ownerModel
	}
	return &c.plugin.ownerModel
}

func (c *actionCall) collection() (*openCollection, error) {
	key, err := c.text("collection")
	if err != nil {
		return nil, err
	}
	return c.session.openCollection(c.owner(), key, c.action.Name)
}

func (c *actionCall) object(name string) (pxl.Map, error) {
	m, ok := c.input[name].(pxl.Map)
	if !ok {
		return nil, invalidInput("%s: %s is not an object", c.action.Name, name)
	}
	return m, nil
}

// checked gives the JSON of a record's fields. A patch may leave fields out
// but not change the key, which is what the record is found by.
func (o *openCollection) checked(record pxl.Map, patch bool) (map[string]any, error) {
	for name := range record {
		if o.field(name) == nil {
			return nil, errRecord("a field of the record is not a field of %s", o.key)
		}
	}
	out := map[string]any{}
	for _, f := range o.fields {
		v, given := record[f.name]
		switch {
		case !given && patch:
			continue
		case given && patch && slices.Contains(o.primaryKey, f.name):
			return nil, errRecord("the key field %s of %s cannot be patched", f.name, o.key)
		case !given && f.typ != nil && !f.typ.Nullable():
			return nil, errRecord("field %s of %s is missing", f.name, o.key)
		}
		typed, err := mapJSON(f.typ, jsonOf(v), f.name)
		if err != nil {
			return nil, errRecord("field %s of %s is not a %s", f.name, o.key, f.typ)
		}
		out[f.name] = jsonOf(typed)
	}
	return out, nil
}

// keyOf is the key of a record: its key field as a text, or a JSON list of
// several.
func (o *openCollection) keyOf(row map[string]any) (string, error) {
	keys := make([]any, len(o.primaryKey))
	for i, name := range o.primaryKey {
		keys[i] = row[name]
	}
	var one any = keys
	if len(keys) == 1 {
		one = keys[0]
		if s, ok := one.(string); ok {
			return s, nil
		}
	}
	data, err := json.Marshal(one)
	if err != nil {
		return "", errRecord("the key of a record of %s has no JSON form", o.key)
	}
	return string(data), nil
}

// encode gives the stored form of a record, within db.recordBytes.
func (o *openCollection) encode(row map[string]any, sensitive bool) (json.RawMessage, error) {
	plain, err := json.Marshal(row)
	if err != nil {
		return nil, errRecord("a record of %s has no JSON form", o.key)
	}
	if int64(len(plain)) > o.set.Get(limits.DBRecordBytes) {
		return nil, o.errLimit(limits.DBRecordBytes)
	}
	data, err := json.Marshal(storedRow{Version: o.version, Row: row, Sensitive: sensitive})
	if err != nil {
		return nil, errRecord("a record of %s has no JSON form", o.key)
	}
	return data, nil
}

func (o *openCollection) decode(r Record) (storedRow, error) {
	var out storedRow
	if !readInto(r.Value, &out) {
		return out, errRecord("a stored record of %s is not readable", o.key)
	}
	out.Row = o.migrate(out.Row, out.Version)
	return out, nil
}

// typed gives a stored record as a value.
func (o *openCollection) typed(row map[string]any) (pxl.Map, error) {
	out := make(pxl.Map, len(o.fields))
	for _, f := range o.fields {
		v, err := mapJSON(f.typ, row[f.name], f.name)
		if err != nil {
			return nil, errRecord("a stored record of %s: field %s is not a %s", o.key, f.name, f.typ)
		}
		out[f.name] = v
	}
	return out, nil
}

// hasRoom refuses one record more than db.collectionRecords.
func (o *openCollection) hasRoom(ctx context.Context) error {
	limit, n := o.set.Get(limits.DBCollectionRecords), int64(0)
	err := o.store.each(ctx, o.name, int(o.set.Get(limits.DBQueryRows)), func(Record) (bool, error) {
		n++
		return n < limit, nil
	})
	if err == nil && n >= limit {
		return o.errLimit(limits.DBCollectionRecords)
	}
	return err
}

// wrote tells the data layer that a database source may show something else.
func (c *actionCall) wrote(res actionResult, err error) (actionResult, error) {
	if l, ok := c.session.loader.(*dataLoader); ok && err == nil {
		l.writes++
	}
	return res, err
}

// runDBInsert adds a record and gives its key.
func runDBInsert(ctx context.Context, c *actionCall) (actionResult, error) {
	o, err := c.collection()
	if err != nil {
		return actionResult{}, err
	}
	record, err := c.object("record")
	if err != nil {
		return actionResult{}, err
	}
	row, err := o.checked(record, false)
	if err != nil {
		return actionResult{}, err
	}
	key, err := o.keyOf(row)
	if err != nil {
		return actionResult{}, err
	}
	data, err := o.encode(row, c.sensitive["record"])
	if err != nil {
		return actionResult{}, err
	}
	if err := o.hasRoom(ctx); err != nil {
		return actionResult{}, err
	}
	_, err = o.store.Put(ctx, o.name, Record{Key: key, Value: data})
	if hasCode(err, plxerr.UserDataConflict) {
		return actionResult{}, stepError(kindValidation, plxerr.DBKeyConflict, "dbInsert: %s already has a record with that key", o.key)
	}
	if err != nil {
		return actionResult{}, o.store.failed(err)
	}
	return c.wrote(actionResult{output: key, sensitive: c.sensitive["record"]}, nil)
}

// runDBUpdate changes fields of a record. When the record changes at the
// same moment, the patch is applied to what it is then.
func runDBUpdate(ctx context.Context, c *actionCall) (actionResult, error) {
	o, err := c.collection()
	if err != nil {
		return actionResult{}, err
	}
	key, err := c.text("key")
	if err != nil {
		return actionResult{}, err
	}
	patch, err := c.object("patch")
	if err != nil {
		return actionResult{}, err
	}
	fields, err := o.checked(patch, true)
	if err != nil {
		return actionResult{}, err
	}
	return c.wrote(actionResult{}, o.store.change(ctx, o.name, key, storeAttempts, func(was Record) (json.RawMessage, error) {
		if was.Version == 0 {
			return nil, stepError(kindValidation, plxerr.DBRecordNotFound, "dbUpdate: no record of %s has that key", o.key)
		}
		old, err := o.decode(was)
		if err != nil {
			return nil, err
		}
		row := make(map[string]any, len(o.fields))
		for _, f := range o.fields {
			row[f.name] = old.Row[f.name]
		}
		maps.Copy(row, fields)
		return o.encode(row, old.Sensitive || c.sensitive["patch"])
	}))
}

// runDBUpsert writes a whole record under a key.
func runDBUpsert(ctx context.Context, c *actionCall) (actionResult, error) {
	o, err := c.collection()
	if err != nil {
		return actionResult{}, err
	}
	key, err := c.text("key")
	if err != nil {
		return actionResult{}, err
	}
	record, err := c.object("record")
	if err != nil {
		return actionResult{}, err
	}
	row, err := o.checked(o.withKey(record, key), false)
	if err != nil {
		return actionResult{}, err
	}
	if own, err := o.keyOf(row); err != nil || own != key {
		return actionResult{}, errRecord("dbUpsert: the record has another key than the one given")
	}
	data, err := o.encode(row, c.sensitive["record"])
	if err != nil {
		return actionResult{}, err
	}
	return c.wrote(actionResult{}, o.store.change(ctx, o.name, key, 1, func(was Record) (json.RawMessage, error) {
		if was.Version == 0 {
			if err := o.hasRoom(ctx); err != nil {
				return nil, err
			}
		}
		return data, nil
	}))
}

// withKey puts the key into a record that leaves its key field out.
func (o *openCollection) withKey(record pxl.Map, key string) pxl.Map {
	if len(o.primaryKey) != 1 {
		return record
	}
	name := o.primaryKey[0]
	f := o.field(name)
	if _, given := record[name]; given || f == nil || f.typ == nil {
		return record
	}
	var v pxl.Value = key
	if k := f.typ.Kind(); k == pxl.KindInt || k == pxl.KindDuration {
		n, err := strconv.ParseInt(key, 10, 64)
		if err != nil {
			return record // Reported as missing.
		}
		v = n
	}
	out := maps.Clone(record)
	out[name] = v
	return out
}

func runDBDelete(ctx context.Context, c *actionCall) (actionResult, error) {
	o, err := c.collection()
	if err != nil {
		return actionResult{}, err
	}
	key, err := c.text("key")
	if err != nil {
		return actionResult{}, err
	}
	return c.wrote(actionResult{}, o.store.remove(ctx, o.name, key))
}

// recordQuery is a query of a collection (DB-006): the filter, then the
// order, then where, and the page is cut from what is left.
type recordQuery struct {
	filter        *recordFilter
	orderBy       string
	descending    bool
	limit, offset int64
	where         func(record pxl.Map) (bool, error)
}

// runDBQuery gives the records of a collection.
func runDBQuery(ctx context.Context, c *actionCall) (actionResult, error) {
	o, err := c.collection()
	if err != nil {
		return actionResult{}, err
	}
	q := recordQuery{limit: defaultQueryLimit, descending: c.input["descending"] == true}
	q.orderBy, _ = c.input["orderBy"].(string)
	for name, into := range map[string]*int64{"limit": &q.limit, "offset": &q.offset} {
		if v := c.input[name]; v != nil {
			n, ok := v.(int64)
			if !ok {
				return actionResult{}, invalidInput("dbQuery: %s is not an int", name)
			}
			*into = n
		}
	}
	if w := c.raw("where"); w != nil {
		q.where = func(record pxl.Map) (bool, error) {
			v, err := eval(w, c.env.with("record", record))
			if err != nil {
				return false, errQuery("the condition of a query of %s could not be evaluated", o.key)
			}
			return v == true, nil
		}
	}
	rows, sensitive, err := o.query(ctx, q)
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{output: rows, sensitive: sensitive || o.sensitive(c.session)}, nil
}

// defaultQueryLimit is what dbQuery takes when it names no limit, as its
// contract in the action registry says.
const defaultQueryLimit = 100

// sensitive says whether a field of the collection is.
func (o *openCollection) sensitive(s *Session) bool {
	return slices.ContainsFunc(o.fields, func(f *collectionField) bool { return f.sensitive || s.sensitiveType(o.owner, f.typ, nil) })
}

// query reads the collection and says whether a record in the result was
// written from a sensitive value.
func (o *openCollection) query(ctx context.Context, q recordQuery) (pxl.List, bool, error) {
	if err := o.check(q); err != nil {
		return nil, false, err
	}
	found, err := o.matching(ctx, q)
	if err != nil {
		return nil, false, err
	}
	out, sensitive, skip := pxl.List{}, false, q.offset
	limit := min(q.limit, o.set.Get(limits.DBQueryRows))
	for _, r := range found {
		if int64(len(out)) >= limit {
			break
		}
		record, err := o.typed(r.Row)
		if err != nil {
			return nil, false, err
		}
		if q.where != nil {
			if ok, err := q.where(record); err != nil {
				return nil, false, err
			} else if !ok {
				continue
			}
		}
		if skip > 0 {
			skip--
			continue
		}
		out, sensitive = append(out, record), sensitive || r.Sensitive
	}
	return out, sensitive, nil
}

func (o *openCollection) check(q recordQuery) error {
	if q.limit < 0 || q.offset < 0 {
		return errQuery("the limit and the offset of a query are not negative")
	}
	if q.orderBy != "" {
		switch f := o.field(q.orderBy); {
		case f == nil:
			return errQuery("%s is not a field of %s", q.orderBy, o.key)
		case fieldKindOf(f.typ) == fieldJSON:
			return errQuery("%s (%s) cannot be sorted", q.orderBy, f.typ)
		}
	}
	return q.filter.check(o.collectionModel)
}

// matching gives the records the filter lets through, in order.
func (o *openCollection) matching(ctx context.Context, q recordQuery) ([]storedRow, error) {
	type keyed struct {
		key string
		row storedRow
	}
	var all []keyed
	err := o.store.each(ctx, o.name, int(o.set.Get(limits.DBQueryRows)), func(r Record) (bool, error) {
		row, err := o.decode(r)
		if err != nil {
			return false, err
		}
		if q.filter.matches(row.Row) {
			all = append(all, keyed{key: r.Key, row: row})
		}
		return true, nil
	})
	if err != nil {
		return nil, err
	}
	slices.SortStableFunc(all, func(a, b keyed) int {
		c := 0
		if q.orderBy != "" {
			c = compareJSON(a.row.Row[q.orderBy], b.row.Row[q.orderBy])
			if q.descending {
				c = -c
			}
		}
		return cmp.Or(c, strings.Compare(a.key, b.key))
	})
	out := make([]storedRow, len(all))
	for i, k := range all {
		out[i] = k.row
	}
	return out, nil
}

// watch loads a database source. A device follows the collection; here the
// source is read again when an action of the session has written.
func (l *dataLoader) watch(ctx context.Context, sc *scopeState, spec *sourceSpec, env evalEnv) error {
	d := spec.database
	o, err := l.s.openCollection(spec.owner, d.collection, "source "+spec.model.name)
	if err != nil {
		return err
	}
	params, err := spec.inputs(env)
	if err != nil {
		return err
	}
	q := recordQuery{orderBy: d.orderBy, descending: d.descending, limit: l.s.rel.limits.Get(limits.DBQueryRows), offset: d.offset}
	if d.limit != nil {
		q.limit = *d.limit
	}
	if q.filter, err = d.filter.bind(params); err != nil {
		return err
	}
	rows, sensitive, err := o.query(ctx, q)
	if err != nil {
		return err
	}
	sc.derived[derivedData(spec.model.name)] = sensitive || o.sensitive(l.s)
	sc.setData(spec.model.name, pxl.Map{"value": rows, "loading": false, "error": nil, "hasMore": false, "status": "ready"})
	return nil
}

// derivedData is the name a source has among the derived entries of its
// scope. No entry's name holds a slash.
func derivedData(source string) string { return "data/" + source }
