// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegatetest_test

import (
	"encoding/json"
	"errors"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	authtest "github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
)

var alice = userdata.DelegatePerson{UserID: "alice"}

func start(t *testing.T, o delegatetest.Options) *delegatetest.Server {
	t.Helper()
	s, err := delegatetest.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(s.Close)
	return s
}

// ask sends a request and returns the reply as JSON.
func ask(t *testing.T, s *delegatetest.Server, r userdata.DelegateRequest) map[string]any {
	t.Helper()
	reply, err := s.Answer(marshal(t, r))
	if err != nil {
		t.Fatal(err)
	}
	var out map[string]any
	if err := json.Unmarshal(marshal(t, reply), &out); err != nil {
		t.Fatal(err)
	}
	return out
}

func marshal(t *testing.T, v any) []byte {
	t.Helper()
	out, err := json.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

func put(id, key, value, version string) userdata.DelegateRequest {
	return userdata.DelegateRequest{ID: id, Op: userdata.DelegatePut, Person: alice, Collection: "c", Key: &key, Value: &value, Version: version}
}

// Verifies: USSD-034.
// The reference delegate refuses a request that is not of the contract.
func TestRefuses_USSD_034(t *testing.T) {
	t.Parallel()
	s := start(t, delegatetest.Options{})
	key := "k"
	for name, r := range map[string]userdata.DelegateRequest{
		"no ID":            {Op: userdata.DelegateGet, Person: alice, Collection: "c", Key: &key},
		"no person":        {ID: "1", Op: userdata.DelegateGet, Collection: "c", Key: &key},
		"two persons":      {ID: "1", Op: userdata.DelegateGet, Person: userdata.DelegatePerson{UserID: "a", MSISDN: "+1"}, Collection: "c", Key: &key},
		"unknown op":       {ID: "1", Op: "drop", Person: alice},
		"no collection":    {ID: "1", Op: userdata.DelegateGet, Person: alice, Key: &key},
		"no key":           {ID: "1", Op: userdata.DelegateDelete, Person: alice, Collection: "c"},
		"put of no value":  {ID: "1", Op: userdata.DelegatePut, Person: alice, Collection: "c", Key: &key},
		"cursor, no dot":   {ID: "1", Op: userdata.DelegateList, Person: alice, Collection: "c", Cursor: "abc"},
		"cursor, bad text": {ID: "1", Op: userdata.DelegateExport, Person: alice, Cursor: "!.!"},
	} {
		if _, err := s.Answer(marshal(t, r)); !errors.Is(err, authtest.ErrRequest) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := s.Answer([]byte("{")); !errors.Is(err, authtest.ErrRequest) {
		t.Errorf("broken JSON: %v", err)
	}
}

// Verifies: USSD-034.
// A write and a delete name the version they change, a repeated write is
// answered as the first, records are kept to the limit, and erasing one
// person leaves another's records.
func TestRecords_USSD_034(t *testing.T) {
	t.Parallel()
	s := start(t, delegatetest.Options{MaxRecords: 2})
	get := func(key string) map[string]any {
		return ask(t, s, userdata.DelegateRequest{ID: "g", Op: userdata.DelegateGet, Person: alice, Collection: "c", Key: &key})
	}
	first := ask(t, s, put("1", "a", "one", ""))
	if got := ask(t, s, put("1", "a", "one", "")); got["version"] != first["version"] || got["outcome"] != first["outcome"] {
		t.Errorf("a repeated write = %v, the first %v", got, first)
	}
	if got := ask(t, s, put("2", "a", "two", "")); got["outcome"] != string(userdata.DelegateConflict) {
		t.Errorf("a second new record = %v", got)
	}
	if got := get("a"); got["value"] != "one" || got["found"] != true {
		t.Errorf("the record = %v", got)
	}
	third := ask(t, s, put("3", "b", "three", ""))
	if got := ask(t, s, put("3b", "b", "new", "stale")); got["outcome"] != string(userdata.DelegateConflict) || get("b")["value"] != "three" {
		t.Errorf("a write of another version = %v", got)
	}
	version, _ := third["version"].(string)
	if got := ask(t, s, put("3c", "b", "new", version)); got["version"] == version || get("b")["value"] != "new" {
		t.Errorf("a write of the version there is = %v", got)
	}
	if got := ask(t, s, put("4", "d", "four", "")); got["outcome"] != string(userdata.DelegateFull) {
		t.Errorf("a record beyond the limit = %v", got)
	}
	key := "a"
	remove := userdata.DelegateRequest{ID: "5", Op: userdata.DelegateDelete, Person: alice, Collection: "c", Key: &key, Version: "stale"}
	if got := ask(t, s, remove); got["outcome"] != string(userdata.DelegateConflict) || get("a")["found"] != true {
		t.Errorf("a delete of another version = %v", got)
	}
	remove.Version, _ = first["version"].(string)
	if got := ask(t, s, remove); got["outcome"] != string(userdata.DelegateOK) || get("a")["found"] == true {
		t.Errorf("a delete = %v", got)
	}

	other := put("6", "a", "bob's", "")
	other.Person = userdata.DelegatePerson{MSISDN: "+251911234567"}
	ask(t, s, other)
	erased := ask(t, s, userdata.DelegateRequest{ID: "7", Op: userdata.DelegateErase, Person: alice})
	if erased["erased"] != float64(1) || get("b")["found"] == true {
		t.Errorf("erase = %v", erased)
	}
	exported := ask(t, s, userdata.DelegateRequest{ID: "8", Op: userdata.DelegateExport, Person: other.Person})
	if records, _ := exported["records"].([]any); len(records) != 1 {
		t.Errorf("the other person's records = %v", exported)
	}
}

// Verifies: USSD-034.
// A page ends at the record limit, the size limit or the server's own, and its
// cursor leads to the rest. It always holds a record.
func TestPages_USSD_034(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		options  delegatetest.Options
		limit    int
		maxBytes int64
		first    int
	}{
		"everything":  {first: 3},
		"the request": {limit: 2, first: 2},
		"the server":  {options: delegatetest.Options{PageRecords: 1}, first: 1},
		"the size":    {maxBytes: 1, first: 1},
	} {
		s := start(t, c.options)
		for _, key := range []string{"c", "a", "b"} {
			ask(t, s, put(key, key, "v", ""))
		}
		r := userdata.DelegateRequest{ID: "l", Op: userdata.DelegateList, Person: alice, Collection: "c", Limit: c.limit, MaxBytes: c.maxBytes}
		page := ask(t, s, r)
		records, _ := page["records"].([]any)
		cursor, more := page["next"].(string)
		if len(records) != c.first || more != (c.first < 3) {
			t.Errorf("%s: %d records, more: %t", name, len(records), more)
			continue
		}
		if !more {
			continue
		}
		r.Cursor, r.Limit, r.MaxBytes = cursor, 0, 0
		rest, _ := ask(t, s, r)["records"].([]any)
		if len(rest) == 0 || rest[0].(map[string]any)["key"] == records[0].(map[string]any)["key"] {
			t.Errorf("%s: the next page = %v", name, rest)
		}
	}
}

// Verifies: USSD-034.
// The server is reached over its client certificate, and not at all once it
// is closed.
func TestTransport_USSD_034(t *testing.T) {
	t.Parallel()
	s := start(t, delegatetest.Options{})
	transport, err := s.Transport(10*time.Second, 1<<16)
	if err != nil {
		t.Fatal(err)
	}
	write := put("1", "a", "one", "")
	write.V = delegate.Version
	body := marshal(t, write)
	if reply, err := transport.Do(t.Context(), userdata.DelegatePut, body); err != nil || len(reply) == 0 {
		t.Fatalf("a write over the transport: %v", err)
	}
	s.Close()
	if _, err := transport.Do(t.Context(), userdata.DelegatePut, body); err == nil {
		t.Error("a closed server answered")
	}
}
