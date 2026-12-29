// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Delegate is the storage delegate of one environment of an app.
type Delegate struct {
	// EnvironmentID is the environment as a Scope names it.
	EnvironmentID string
	// App and Environment are the names the institution knows them by, the
	// same that its auth delegate gets.
	App, Environment string
	// Transport carries the calls: delegate.HTTPS over mutual TLS, or a Plux
	// Function.
	Transport delegate.Transport
}

// DelegatesFunc returns the storage delegates of an app. Every operation asks
// it, so a source that has to reach for them caches them.
type DelegatesFunc func(ctx context.Context, organization, app string) ([]Delegate, error)

// DelegatedOptions configures a Delegated.
type DelegatedOptions struct {
	Delegates DelegatesFunc
	Limits    LimitsFunc
}

// Delegated is the user-data store of the apps whose institution keeps the
// data itself (CHN-017). Plux passes the records on and stores none of them.
type Delegated struct{ o DelegatedOptions }

// NewDelegated returns the store.
func NewDelegated(o DelegatedOptions) (*Delegated, error) {
	if o.Delegates == nil || o.Limits == nil {
		return nil, errors.New("userdata: delegates and limits are required")
	}
	return &Delegated{o: o}, nil
}

// For returns the store of one person in one environment of an app. Without
// an identity from the institution the person is named by the number.
func (d *Delegated) For(s Scope) (textrt.Store, error) {
	person := DelegatePerson{UserID: s.User}
	if s.User == "" {
		person.MSISDN = s.Number
	}
	if person.UserID == "" && person.MSISDN == "" {
		return nil, errors.New("userdata: a store belongs to a person")
	}
	return &delegatedStore{d: d, scope: s, person: person, versions: map[int64]string{}}, nil
}

// storageDelegate is how errors name the other side.
var storageDelegate = delegate.Source{Name: "the storage delegate", Code: plxerr.UserDataDelegateFailed}

// exchange is what the calls of one operation share.
type exchange struct {
	to     Delegate
	person DelegatePerson
	set    limits.Set
}

// maxReply is the largest reply of this exchange.
func (x exchange) maxReply() int64 { return x.set.Get(limits.UserDataDelegateResponseBytes) }

// do makes one call.
func (x exchange) do(ctx context.Context, r DelegateRequest) (*delegate.Reply, error) {
	reply, _, err := x.send(ctx, r)
	return reply, err
}

// send makes one call. It sends a request a second time, and says so, when
// the connection broke before an answer began and the request does no harm
// twice.
func (x exchange) send(ctx context.Context, r DelegateRequest) (read *delegate.Reply, repeated bool, err error) {
	r.V, r.ID, r.App, r.Environment, r.Person = delegate.Version, rand.Text(), x.to.App, x.to.Environment, x.person
	for _, text := range []*string{&r.Collection, r.Key, r.Value, &r.After} {
		// JSON would replace such bytes, and two keys could become one.
		if text != nil && !utf8.ValidString(*text) {
			return nil, false, plxerr.New(plxerr.InvalidFormat, "the name or the value of a user-data record is not UTF-8")
		}
	}
	body, err := json.Marshal(r)
	if err != nil {
		return nil, false, fmt.Errorf("userdata: write the request: %w", err)
	}
	ctx, cancel := context.WithTimeout(ctx, time.Duration(x.set.Get(limits.UserDataDelegateTimeout))*time.Millisecond)
	defer cancel()
	reply, err := x.to.Transport.Do(ctx, r.Op, body)
	if err != nil && repeatable(r) && delegate.Unanswered(err) && ctx.Err() == nil {
		repeated = true
		reply, err = x.to.Transport.Do(ctx, r.Op, body)
	}
	if err != nil {
		return nil, repeated, plxerr.Wrap(plxerr.UserDataDelegateFailed, err, "the storage delegate did not answer %s", r.Op)
	}
	if most := x.maxReply(); int64(len(reply)) > most {
		return nil, repeated, plxerr.New(plxerr.UserDataDelegateFailed, "the storage delegate's reply is larger than %d bytes (userData.delegateResponseBytes)", most)
	}
	read, err = delegate.OpenReply(storageDelegate, reply)
	return read, repeated, err //nolint:wrapcheck // a coded error that names the delegate
}

// repeatable reports whether the delegate may receive a request twice: it
// reads, or it names the version it changes, which is there only once.
func repeatable(r DelegateRequest) bool {
	switch r.Op {
	case DelegateGet, DelegateList, DelegateExport:
		return true
	case DelegatePut, DelegateDelete:
		return r.Version != ""
	default:
		return false
	}
}

// rememberedVersions is how many versions a store keeps at hand. One it has
// forgotten is read again, so this bounds memory and nothing else.
const rememberedVersions = 1024

// delegatedStore is the records of one person at the institution.
type delegatedStore struct {
	d      *Delegated
	scope  Scope
	person DelegatePerson

	mu sync.Mutex
	// versions are the versions seen, in the words of the delegate, by their
	// numbers.
	versions map[int64]string
}

// open finds the delegate and the limits for one operation.
func (s *delegatedStore) open(ctx context.Context) (exchange, error) {
	delegates, set, err := s.d.of(ctx, s.scope.Organization, s.scope.App)
	if err != nil {
		return exchange{}, err
	}
	for _, to := range delegates {
		if to.EnvironmentID == s.scope.Environment && to.Transport != nil {
			return exchange{to: to, person: s.person, set: set}, nil
		}
	}
	return exchange{}, plxerr.New(plxerr.UserDataDelegateFailed, "the app has no storage delegate for this environment")
}

// of returns the delegates and the limits of an app.
func (d *Delegated) of(ctx context.Context, organization, app string) ([]Delegate, limits.Set, error) {
	delegates, err := d.o.Delegates(ctx, organization, app)
	if err != nil {
		return nil, limits.Set{}, fmt.Errorf("userdata: the storage delegates of the app: %w", err)
	}
	set, err := d.o.Limits(ctx, organization, app)
	if err != nil {
		return nil, limits.Set{}, fmt.Errorf("userdata: limits: %w", err)
	}
	return delegates, set, nil
}

// Get returns a record; its Version is zero when there is none.
func (s *delegatedStore) Get(ctx context.Context, collection, key string) (textrt.Record, error) {
	x, err := s.open(ctx)
	if err != nil {
		return textrt.Record{}, err
	}
	record, _, err := s.get(ctx, x, collection, key)
	return record, err
}

// get reads a record and its version in the words of the delegate.
func (s *delegatedStore) get(ctx context.Context, x exchange, collection, key string) (textrt.Record, string, error) {
	reply, err := x.do(ctx, DelegateRequest{Op: DelegateGet, Collection: collection, Key: &key, MaxBytes: x.maxReply()})
	if err != nil {
		return textrt.Record{}, "", err
	}
	if !delegate.Required[bool](reply, "found") {
		return textrt.Record{}, "", reply.Err() //nolint:wrapcheck // a coded error that names the delegate
	}
	value, version := content(reply)
	if err := reply.Err(); err != nil {
		return textrt.Record{}, "", err //nolint:wrapcheck // a coded error that names the delegate
	}
	return textrt.Record{Key: key, Value: value, Version: s.remember(version)}, version, nil
}

// content reads the value and the version of a record.
func content(r *delegate.Reply) (value json.RawMessage, version string) {
	value = json.RawMessage(delegate.Required[string](r, "value"))
	if !json.Valid(value) {
		r.Fail("member value of the storage delegate's reply is not JSON in a string")
	}
	return value, r.Text("version")
}

// List returns the records of a collection in the order of their keys, after
// the given key, at most limit of them. The delegate decides how many it
// sends at once.
func (s *delegatedStore) List(ctx context.Context, collection, after string, limit int) ([]textrt.Record, error) {
	if limit <= 0 {
		return nil, nil
	}
	x, err := s.open(ctx)
	if err != nil {
		return nil, err
	}
	var out []textrt.Record
	request := DelegateRequest{Op: DelegateList, Collection: collection, After: after, MaxBytes: x.maxReply()}
	for {
		request.Limit = limit - len(out)
		reply, err := x.do(ctx, request)
		if err != nil {
			return nil, err
		}
		records, next, err := page(reply)
		if err != nil {
			return nil, err
		}
		if len(records) > request.Limit {
			reply.Fail("the storage delegate's reply has more than the %d records asked for", request.Limit)
		}
		for _, r := range records {
			if !follows(r.key, out, after) {
				reply.Fail("the records of the storage delegate's reply do not ascend by key from where the list begins")
			}
			out = append(out, textrt.Record{Key: r.key, Value: r.value, Version: s.remember(r.version)})
		}
		if err := reply.Err(); err != nil {
			return nil, err //nolint:wrapcheck // a coded error that names the delegate
		}
		if next == "" || len(out) >= limit {
			return out, nil
		}
		request.Cursor = next
	}
}

// follows reports whether a key comes after the records a list has so far. The
// session goes on after the last key, so one out of order would hide a
// record.
func follows(key string, records []textrt.Record, after string) bool {
	if len(records) > 0 {
		return key > records[len(records)-1].Key
	}
	return after == "" || key > after
}

// entry is a record of a page. Only an export names the collection.
type entry struct {
	collection, key string
	value           json.RawMessage
	version         string
}

// page reads the records of a page, and the cursor of the following one or
// nothing. A page before another one holds at least a record, so that no
// delegate can keep a session in a loop.
func page(reply *delegate.Reply) (records []entry, next string, err error) {
	for _, members := range delegate.Required[[]map[string]json.RawMessage](reply, "records") {
		r := reply.Within(members)
		record := entry{key: delegate.Required[string](r, "key")}
		record.collection, _ = delegate.Optional[string](r, "collection")
		record.value, record.version = content(r)
		records = append(records, record)
	}
	next, more := delegate.Optional[string](reply, "next")
	if more && (next == "" || len(records) == 0) {
		reply.Fail("member next of the storage delegate's reply is empty or follows a page without records")
	}
	return records, next, reply.Err() //nolint:wrapcheck // a coded error that names the delegate
}

// Put writes a record if its stored version is still r.Version, zero for a
// new one, and returns the new version.
func (s *delegatedStore) Put(ctx context.Context, collection string, r textrt.Record) (int64, error) {
	x, err := s.open(ctx)
	if err != nil {
		return 0, err
	}
	if _, err := checkRecord(x.set, r); err != nil {
		return 0, err
	}
	value := string(r.Value)
	request := DelegateRequest{Op: DelegatePut, Collection: collection, Key: &r.Key, Value: &value}
	if r.Version != 0 {
		if request.Version, _, err = s.expected(ctx, x, collection, r.Key, r.Version); err != nil {
			return 0, err
		}
		if request.Version == "" {
			return 0, conflict()
		}
	}
	reply, err := x.write(ctx, request)
	if err != nil {
		return 0, err
	}
	version := reply.Text("version")
	if version == request.Version {
		reply.Fail("member version of the storage delegate's reply is the one the record had before")
	}
	if err := reply.Err(); err != nil {
		return 0, err //nolint:wrapcheck // a coded error that names the delegate
	}
	return s.remember(version), nil
}

// Delete removes a record if its stored version is still version; deleting
// one that is not there succeeds.
func (s *delegatedStore) Delete(ctx context.Context, collection, key string, version int64) error {
	x, err := s.open(ctx)
	if err != nil {
		return err
	}
	expected, exists, err := s.expected(ctx, x, collection, key, version)
	if err != nil || !exists {
		return err
	}
	if expected == "" {
		return conflict()
	}
	_, err = x.write(ctx, DelegateRequest{Op: DelegateDelete, Collection: collection, Key: &key, Version: expected})
	return err
}

// write sends a put or a delete and turns its outcome into an error.
//
// A conflict in answer to a request that was sent twice can be the work of
// the first one, followed by that of somebody else. It is not reported as a
// conflict, because the caller would read the record and make its change
// again.
func (x exchange) write(ctx context.Context, r DelegateRequest) (*delegate.Reply, error) {
	reply, repeated, err := x.send(ctx, r)
	if err != nil {
		return nil, err
	}
	switch delegate.Required[DelegateOutcome](reply, "outcome") {
	case DelegateOK:
	case DelegateConflict:
		if repeated {
			return nil, plxerr.New(plxerr.UserDataDelegateFailed, "the connection to the storage delegate broke during %s and the record has changed, so it is not known whether the first attempt was carried out", r.Op)
		}
		return nil, conflict()
	case DelegateFull:
		return nil, plxerr.New(plxerr.UserDataQuotaExceeded, "the institution keeps no more records for this person")
	default:
		reply.Fail("member outcome of the storage delegate's reply is not a known outcome")
	}
	return reply, reply.Err() //nolint:wrapcheck // a coded error that names the delegate
}
