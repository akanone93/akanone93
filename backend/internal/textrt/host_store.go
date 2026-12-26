// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"maps"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// storeAttempts is how often a write is tried when another session of the
// person changes the record at the same moment. It bounds a loop and is no
// limit a tenant may tune.
const storeAttempts = 4

// userStore is the store of the person as the parts of this package use it:
// its errors are errors of a step.
type userStore struct {
	Store
	what string
}

func (s *Session) userStore(what string) (*userStore, error) {
	if st := s.host.Store(); st != nil {
		return &userStore{Store: st, what: what}, nil
	}
	return nil, stepError(kindCustom, plxerr.UserDataModeUnset, "%s: the app has chosen no store for text channels", what)
}

func (u *userStore) failed(err error) error {
	if hasCode(err, plxerr.UserDataConflict) {
		return stepError(kindCustom, plxerr.UserDataConflict, "%s: the record was changed meanwhile", u.what)
	}
	return hostError(u.what, err, plxerr.DBStoreFailed, kindCustom)
}

func (u *userStore) get(ctx context.Context, collection, key string) (Record, error) {
	r, err := u.Get(ctx, collection, key)
	if err != nil {
		return Record{}, u.failed(err)
	}
	return r, nil
}

// change writes what next makes of the record that is stored now. When the
// record changes in between, it is read again and next is asked again, up to
// attempts times.
func (u *userStore) change(ctx context.Context, collection, key string, attempts int, next func(was Record) (json.RawMessage, error)) error {
	for {
		was, err := u.get(ctx, collection, key)
		if err != nil {
			return err
		}
		value, err := next(was)
		if err != nil {
			return err
		}
		attempts--
		_, err = u.Put(ctx, collection, Record{Key: key, Value: value, Version: was.Version})
		if err == nil {
			return nil
		}
		if attempts <= 0 || !hasCode(err, plxerr.UserDataConflict) {
			return u.failed(err)
		}
	}
}

// remove deletes a record that is stored now; one that is not there is no
// error.
func (u *userStore) remove(ctx context.Context, collection, key string) error {
	was, err := u.get(ctx, collection, key)
	if err != nil || was.Version == 0 {
		return err
	}
	if err := u.Delete(ctx, collection, key, was.Version); err != nil {
		return u.failed(err)
	}
	return nil
}

// each gives the records of a collection in the order of their keys, until
// take returns false.
func (u *userStore) each(ctx context.Context, collection string, page int, take func(r Record) (bool, error)) error {
	after := ""
	for {
		rows, err := u.List(ctx, collection, after, page)
		if err != nil {
			return u.failed(err)
		}
		for _, r := range rows {
			if more, err := take(r); err != nil || !more {
				return err
			}
		}
		if len(rows) < page {
			return nil
		}
		after = rows[len(rows)-1].Key
	}
}

// namespace is the part of the store that belongs to a plugin, or to the
// app: the names of all its collections begin with it, so no plugin sees the
// data of another. A plugin's key holds no slash.
func namespace(plugin string) string {
	if plugin == "" {
		return "app"
	}
	return "plugin." + plugin
}

// pluginKey is the plugin a step acts as, empty for the app.
func (c *actionCall) pluginKey() string {
	if c.plugin == nil {
		return ""
	}
	return c.plugin.key
}

func (c *actionCall) kvCollection() string { return namespace(c.pluginKey()) + "/kv" }

// storedValue is an entry of the key-value store. Sensitive is kept, so that
// a value read back is masked as the one written was.
type storedValue struct {
	Value     any  `json:"v"`
	Sensitive bool `json:"s,omitempty"`
}

func (c *actionCall) text(name string) (string, error) {
	v, ok := c.input[name].(string)
	if !ok {
		return "", invalidInput("%s: %s is not a string", c.action.Name, name)
	}
	return v, nil
}

func (c *actionCall) store() (*userStore, error) { return c.session.userStore(c.action.Name) }

// keyed gives the store and the `key` input of an action.
func (c *actionCall) keyed() (*userStore, string, error) {
	key, err := c.text("key")
	if err != nil {
		return nil, "", err
	}
	st, err := c.store()
	return st, key, err
}

// runKVGet reads an entry, null when there is none.
func runKVGet(ctx context.Context, c *actionCall) (actionResult, error) {
	st, key, err := c.keyed()
	if err != nil {
		return actionResult{}, err
	}
	r, err := st.get(ctx, c.kvCollection(), key)
	if err != nil || r.Version == 0 {
		return actionResult{}, err
	}
	var v storedValue
	if !readInto(r.Value, &v) {
		return actionResult{}, stepError(kindCustom, plxerr.DBStoreFailed, "kvGet: the stored value is not readable")
	}
	return actionResult{output: untypedJSON(v.Value), sensitive: v.Sensitive}, nil
}

// runKVSet writes an entry. Null is no value: the key is removed instead.
func runKVSet(ctx context.Context, c *actionCall) (actionResult, error) {
	st, key, err := c.keyed()
	if err != nil {
		return actionResult{}, err
	}
	if c.input["value"] == nil {
		return actionResult{}, stepError(kindValidation, plxerr.DBRecordInvalid, "kvSet: an entry cannot be null; remove the key instead")
	}
	data, err := json.Marshal(storedValue{Value: jsonOf(c.input["value"]), Sensitive: c.sensitive["value"]})
	if err != nil {
		return actionResult{}, invalidInput("kvSet: the value has no JSON form")
	}
	if err := c.kvFits(ctx, st, key, data); err != nil {
		return actionResult{}, err
	}
	return actionResult{}, st.change(ctx, c.kvCollection(), key, storeAttempts, func(Record) (json.RawMessage, error) { return data, nil })
}

// kvFits keeps the entries of a plugin within db.kvBytes together.
func (c *actionCall) kvFits(ctx context.Context, st *userStore, key string, data []byte) error {
	set := c.session.rel.limits
	limit, size := set.Get(limits.DBKVBytes), int64(len(key)+len(data))
	err := st.each(ctx, c.kvCollection(), int(set.Get(limits.DBQueryRows)), func(r Record) (bool, error) {
		if r.Key != key {
			size += int64(len(r.Key) + len(r.Value))
		}
		return size <= limit, nil
	})
	if err != nil {
		return err
	}
	if size > limit {
		return stepError(kindValidation, plxerr.DBLimitExceeded, "kvSet: the key-value store of a plugin holds %s = %d bytes", limits.DBKVBytes, limit)
	}
	return nil
}

func runKVRemove(ctx context.Context, c *actionCall) (actionResult, error) {
	st, key, err := c.keyed()
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{}, st.remove(ctx, c.kvCollection(), key)
}

func readInto(data []byte, v any) bool {
	tree, ok := readJSON(data)
	if !ok || tree == nil {
		return false
	}
	return decodeNumbers(data, v) == nil
}

// storedState is a persisted entry of the state: its value and the
// fingerprint of the type it was written with. An entry whose type has
// changed starts again from its default.
type storedState struct {
	Fingerprint string `json:"f"`
	Value       any    `json:"v"`
	// Derived says that the value was computed from a sensitive one.
	Derived bool `json:"s,omitempty"`
}

// storedEntry is what the store holds of an entry, as far as is known.
type storedEntry struct{ value pxl.Value }

func persisted(d *stateModel) bool {
	return d.computed == nil && d.typ != nil && (d.persistence == fbs.PersistencePersisted || d.persistence == fbs.PersistenceSecure)
}

func (s *scopeState) stateCollection() string { return namespace(s.env.owner.key) + "/state" }

// stateKey is where an entry is stored. Its ID never changes and belongs to
// one document, so a renamed entry keeps its value.
func (s *scopeState) stateKey(d *stateModel) string { return string(s.kind) + ":" + d.id }

// loadPersisted sets the persisted and secure entries of a scope that has
// just opened to what was stored (STA-003). It reads them once: called
// again for the same scope it does nothing. A store that fails is reported,
// and the defaults stand. It says whether it read anything.
func (l *dataLoader) loadPersisted(ctx context.Context, sc *scopeState) bool {
	return l.readPersisted(ctx, sc, func(*stateModel) bool { return true })
}

// resumePersisted does so for a scope of a restored snapshot. Only entries a
// snapshot leaves out are read; the others are as the person left them.
func (l *dataLoader) resumePersisted(ctx context.Context, sc *scopeState) {
	l.readPersisted(ctx, sc, func(d *stateModel) bool { return d.sensitive })
}

func (l *dataLoader) readPersisted(ctx context.Context, sc *scopeState, wanted func(*stateModel) bool) bool {
	if _, done := l.stored[sc]; done || !slices.ContainsFunc(sc.decl.state, persisted) {
		return false
	}
	known := map[string]*storedEntry{}
	l.stored[sc] = known
	st, err := l.s.userStore("the persisted state")
	for _, d := range sc.decl.state {
		if !persisted(d) {
			continue
		}
		if err == nil && wanted(d) {
			err = l.readEntry(ctx, st, sc, d)
		}
		known[d.name] = &storedEntry{value: sc.values[d.name]}
	}
	if err != nil {
		l.s.report(storeUnavailable(err))
	}
	return true
}

func storeUnavailable(err error) error {
	var e *plxerr.Error
	if errors.As(err, &e) {
		return plxerr.New(plxerr.StateStoreUnavailable, "%s", e.Code.String()+": "+e.Message)
	}
	return plxerr.New(plxerr.StateStoreUnavailable, "the persisted state could not be read or written")
}

func (l *dataLoader) readEntry(ctx context.Context, st *userStore, sc *scopeState, d *stateModel) error {
	r, err := st.get(ctx, sc.stateCollection(), sc.stateKey(d))
	if err != nil || r.Version == 0 {
		return err
	}
	var was storedState
	if !readInto(r.Value, &was) || was.Fingerprint != d.fingerprint {
		return nil
	}
	if v, err := pxl.FromJSON(d.typ, was.Value); err == nil {
		sc.derived[d.name] = was.Derived
		quietly(sc, func() { sc.set(d.name, v) })
		return nil
	}
	l.s.report(plxerr.New(plxerr.StateMigrationFailed, "state %s starts from its default: its stored value could not be read", d.name))
	return nil
}

// savePersisted writes the persisted entries that have changed. The
// executor calls it after the steps of a reply. A failure is reported, and
// the entry is written with its next change.
func (l *dataLoader) savePersisted(ctx context.Context) {
	for _, sc := range l.openScopes() {
		known := l.stored[sc]
		for _, d := range sc.decl.state {
			was := known[d.name]
			if was == nil || sameValue(was.value, sc.values[d.name]) {
				continue
			}
			was.value = sc.values[d.name]
			if err := l.writeEntry(ctx, sc, d); err != nil {
				l.s.report(storeUnavailable(err))
			}
		}
	}
}

// openScopes are the scopes whose persisted state is known, in a fixed order.
func (l *dataLoader) openScopes() []*scopeState {
	out := []*scopeState{l.s.app}
	for _, id := range slices.Sorted(maps.Keys(l.s.plugins)) {
		out = append(out, l.s.plugins[id])
	}
	for _, p := range l.s.pages {
		out = append(out, p.state)
		for _, path := range slices.Sorted(maps.Keys(p.components)) {
			out = append(out, p.components[path].state)
		}
	}
	return out
}

func (l *dataLoader) writeEntry(ctx context.Context, sc *scopeState, d *stateModel) error {
	st, err := l.s.userStore("the persisted state")
	if err != nil {
		return err
	}
	data, err := json.Marshal(storedState{Fingerprint: d.fingerprint, Value: pxl.ToJSON(d.typ, sc.values[d.name]), Derived: sc.derived[d.name]})
	if err != nil {
		return stepError(kindCustom, plxerr.DBStoreFailed, "state %s has no JSON form", d.name)
	}
	return st.change(ctx, sc.stateCollection(), sc.stateKey(d), storeAttempts, func(Record) (json.RawMessage, error) { return data, nil })
}
