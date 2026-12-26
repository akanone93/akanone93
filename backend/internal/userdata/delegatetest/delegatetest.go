// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package delegatetest is a reference storage delegate: an institution's side
// of the contract in docs/reference/ussd-storage-delegate.md, for tests and
// the walkthrough. It keeps the records in memory behind an HTTPS server that
// demands a client certificate, and it can be told to fail.
//
// A Server is safe for concurrent use.
package delegatetest

import (
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	authtest "github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
)

// Options configure a Server. The zero value is usable.
type Options struct {
	// MaxRecords is how many records the institution keeps for a person; zero
	// means any number.
	MaxRecords int
	// PageRecords is the most records in one reply; zero means as many as
	// the request and the size of the reply allow.
	PageRecords int
}

// owner is a person in an environment of an app.
type owner struct {
	app, environment string
	person           userdata.DelegatePerson
}

// name is where a record is among those of its owner.
type name struct{ collection, key string }

func compare(a, b name) int {
	if c := strings.Compare(a.collection, b.collection); c != 0 {
		return c
	}
	return strings.Compare(a.key, b.key)
}

// record is a stored value. writer is the ID of the request that wrote it, by
// which a repeated one is known.
type record struct{ value, version, writer string }

// Server is the reference delegate.
type Server struct {
	*authtest.Listener

	options Options

	mu     sync.Mutex
	people map[owner]map[name]record
}

// New starts a server. The caller closes it.
func New(o Options) (*Server, error) {
	s := &Server{options: o, people: map[owner]map[name]record{}}
	var err error
	if s.Listener, err = authtest.NewListener(httpx.KindStorageDelegate, s.Answer); err != nil {
		return nil, fmt.Errorf("delegatetest: %w", err)
	}
	return s, nil
}

// Transport reaches the server as an installation would.
func (s *Server) Transport(timeout time.Duration, maxReply int64) (delegate.Transport, error) {
	client, err := s.Client(timeout)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: %w", err)
	}
	transport, err := delegate.NewHTTPS(s.Endpoint(), client, maxReply)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: %w", err)
	}
	return transport, nil
}

// Answer decides about one request. It is all an institution writes; the rest
// of the server is transport.
func (s *Server) Answer(body []byte) (any, error) {
	var r userdata.DelegateRequest
	if json.Unmarshal(body, &r) != nil || r.ID == "" || (r.Person.UserID == "") == (r.Person.MSISDN == "") {
		return nil, authtest.ErrRequest
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	who := owner{r.App, r.Environment, r.Person}
	switch r.Op {
	case userdata.DelegateErase:
		n := len(s.people[who])
		delete(s.people, who)
		return userdata.DelegateEraseReply{V: delegate.Version, Erased: int64(n)}, nil
	case userdata.DelegateList, userdata.DelegateExport:
		return s.page(who, r)
	case userdata.DelegateGet, userdata.DelegatePut, userdata.DelegateDelete:
		if r.Collection == "" || r.Key == nil {
			return nil, authtest.ErrRequest
		}
	default:
		return nil, authtest.ErrRequest
	}
	at := name{r.Collection, *r.Key}
	stored, found := s.people[who][at]
	switch r.Op {
	case userdata.DelegateGet:
		return userdata.DelegateGetReply{V: delegate.Version, Found: found, Value: stored.value, Version: stored.version}, nil
	case userdata.DelegatePut:
		return s.put(who, at, r)
	default:
		if found && stored.version != r.Version {
			return outcome(userdata.DelegateConflict), nil
		}
		delete(s.people[who], at)
		return outcome(userdata.DelegateOK), nil
	}
}

func outcome(o userdata.DelegateOutcome) userdata.DelegateWriteReply {
	return userdata.DelegateWriteReply{V: delegate.Version, Outcome: o}
}

// put writes a record. No version is ever used twice, not even for a record
// that was deleted and made again.
func (s *Server) put(who owner, at name, r userdata.DelegateRequest) (any, error) {
	if r.Value == nil {
		return nil, authtest.ErrRequest
	}
	stored, found := s.people[who][at]
	reply := outcome(userdata.DelegateOK)
	switch {
	case found && stored.writer == r.ID:
		// The answer to the first one got lost.
		reply.Version = stored.version
		return reply, nil
	case stored.version != r.Version:
		return outcome(userdata.DelegateConflict), nil
	case !found && s.options.MaxRecords > 0 && len(s.people[who]) >= s.options.MaxRecords:
		return outcome(userdata.DelegateFull), nil
	case s.people[who] == nil:
		s.people[who] = map[name]record{}
	}
	reply.Version = rand.Text()
	s.people[who][at] = record{value: *r.Value, version: reply.Version, writer: r.ID}
	return reply, nil
}

// page returns the records of a collection, or all of them for an export, in
// the order of the bytes of their names, from where the request says.
func (s *Server) page(who owner, r userdata.DelegateRequest) (any, error) {
	names, err := s.names(who, r)
	if err != nil {
		return nil, err
	}
	reply := userdata.DelegatePageReply{V: delegate.Version, Records: []userdata.DelegateRecord{}}
	size := pageBytes
	for i, at := range names {
		stored := s.people[who][at]
		record := userdata.DelegateRecord{Key: at.key, Value: stored.value, Version: stored.version}
		if r.Op == userdata.DelegateExport {
			record.Collection = at.collection
		}
		text, err := json.Marshal(record)
		if err != nil {
			return nil, fmt.Errorf("delegatetest: write a record: %w", err)
		}
		size += int64(len(text)) + 1
		cursor := seal(at)
		full := i > 0 && r.MaxBytes > 0 && size+int64(len(cursor)) > r.MaxBytes
		if full || i == r.Limit && r.Limit > 0 || i == s.options.PageRecords && i > 0 {
			return reply, nil
		}
		reply.Records, reply.Next = append(reply.Records, record), cursor
	}
	reply.Next = ""
	return reply, nil
}

// pageBytes is what a page takes without its records and its cursor.
const pageBytes = int64(64)

// names are the records a page can hold, in order.
func (s *Server) names(who owner, r userdata.DelegateRequest) ([]name, error) {
	from, all := name{r.Collection, r.After}, r.After == ""
	if r.Cursor != "" {
		var err error
		if from, err = open(r.Cursor); err != nil {
			return nil, err
		}
		all = false
	}
	var names []name
	for at := range s.people[who] {
		if (r.Op == userdata.DelegateExport || at.collection == r.Collection) && (all || compare(at, from) > 0) {
			names = append(names, at)
		}
	}
	slices.SortFunc(names, compare)
	return names, nil
}

// seal and open are the form of a cursor, which is the server's own.
func seal(at name) string {
	return base64.RawURLEncoding.EncodeToString([]byte(at.collection)) + "." + base64.RawURLEncoding.EncodeToString([]byte(at.key))
}

func open(cursor string) (name, error) {
	collection, key, ok := strings.Cut(cursor, ".")
	c, errCollection := base64.RawURLEncoding.DecodeString(collection)
	k, errKey := base64.RawURLEncoding.DecodeString(key)
	if !ok || errCollection != nil || errKey != nil {
		return name{}, authtest.ErrRequest
	}
	return name{string(c), string(k)}, nil
}
