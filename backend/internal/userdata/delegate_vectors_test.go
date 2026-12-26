// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata_test

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"reflect"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

const vectorsPath = "../../../schema/testdata/ussd/storage-delegate/vectors.json"

// vectors are the conformance vectors of the contract; their file says how
// to read them.
type vectors struct {
	Exchanges []struct {
		Name  string
		Steps []step
	}
	Refused []struct{ Name, Op, Reply string }
}

type step struct{ Request, Reply json.RawMessage }

func readVectors(t *testing.T) (v vectors) {
	t.Helper()
	text, err := os.ReadFile(vectorsPath)
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(text, &v); err != nil {
		t.Fatal(err)
	}
	if len(v.Exchanges) < 5 || len(v.Refused) < 40 {
		t.Fatalf("there are %d exchanges and %d refused replies; the test would prove little", len(v.Exchanges), len(v.Refused))
	}
	return v
}

// members decodes an object without losing a digit.
func members(t *testing.T, text []byte) (m map[string]any) {
	t.Helper()
	d := json.NewDecoder(bytes.NewReader(text))
	d.UseNumber()
	if err := d.Decode(&m); err != nil {
		t.Fatal(err)
	}
	return m
}

// of the vectors' app, against a transport of the test.
func vectorStore(t *testing.T, transport delegate.Transport) (*userdata.Delegated, textrt.Store) {
	t.Helper()
	d, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: func(context.Context, string, string) ([]userdata.Delegate, error) {
			return []userdata.Delegate{{EnvironmentID: "e", App: "com.example.bank", Environment: "production", Transport: transport}}, nil
		},
		Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	s, err := d.For(userdata.Scope{Organization: "o", App: "a", Environment: "e", User: "vector-person"})
	if err != nil {
		t.Fatal(err)
	}
	return d, s
}

// Verifies: CHN-017, CHN-031.
// The reference delegate answers the exchanges as the vectors say.
func TestDelegateVectors_Institution_CHN_017(t *testing.T) {
	t.Parallel()
	for _, e := range readVectors(t).Exchanges {
		t.Run(e.Name, func(t *testing.T) {
			t.Parallel()
			server, err := delegatetest.New(delegatetest.Options{})
			if err != nil {
				t.Fatal(err)
			}
			t.Cleanup(server.Close)
			versions := map[string]string{}
			for i, s := range e.Steps {
				request := members(t, s.Request)
				request["id"] = strings.Repeat("i", i+1)
				if v, ok := request["version"].(string); ok {
					request["version"] = versions[v]
				}
				body, err := json.Marshal(request)
				if err != nil {
					t.Fatal(err)
				}
				answer, err := server.Answer(body)
				if err != nil {
					t.Fatalf("step %d: %v", i+1, err)
				}
				text, err := json.Marshal(answer)
				if err != nil {
					t.Fatal(err)
				}
				got, want := members(t, text), members(t, s.Reply)
				learn(versions, want, got)
				if !reflect.DeepEqual(resolve(want, versions), any(got)) {
					t.Errorf("step %d: the reply is %s, want %s", i+1, text, s.Reply)
				}
			}
			for a, x := range versions {
				for b, y := range versions {
					if a != b && x == y {
						t.Errorf("%s and %s are one version", a, b)
					}
				}
			}
		})
	}
}

// learn takes the versions a reply gives to the names the vectors use.
func learn(versions map[string]string, want, got any) {
	switch want := want.(type) {
	case map[string]any:
		got, _ := got.(map[string]any)
		for name, w := range want {
			placeholder, _ := w.(string)
			actual, _ := got[name].(string)
			if _, known := versions[placeholder]; name == "version" && !known {
				versions[placeholder] = actual
			}
			learn(versions, w, got[name])
		}
	case []any:
		got, _ := got.([]any)
		for i := range min(len(want), len(got)) {
			learn(versions, want[i], got[i])
		}
	}
}

// resolve puts the versions in the place of their names.
func resolve(v any, versions map[string]string) any {
	switch v := v.(type) {
	case map[string]any:
		out := map[string]any{}
		for name, member := range v {
			out[name] = resolve(member, versions)
		}
		return out
	case []any:
		out := make([]any, len(v))
		for i, member := range v {
			out[i] = resolve(member, versions)
		}
		return out
	case string:
		if actual, ok := versions[v]; ok && strings.HasPrefix(v, "{{") {
			return actual
		}
	}
	return v
}

// Verifies: CHN-017, CHN-031.
// Plux sends the requests of the vectors and reads their replies as they are
// meant. The names of the versions serve as the versions here.
func TestDelegateVectors_Plux_CHN_017(t *testing.T) {
	t.Parallel()
	for _, e := range readVectors(t).Exchanges {
		t.Run(e.Name, func(t *testing.T) {
			t.Parallel()
			var now step
			ids := map[any]bool{}
			d, s := vectorStore(t, delegate.TransportFunc(func(_ context.Context, op string, request []byte) ([]byte, error) {
				got, want := members(t, request), members(t, now.Request)
				if id := got["id"]; id == "" || ids[id] {
					t.Error("a request has no ID of its own")
				}
				ids[got["id"]] = true
				delete(got, "id")
				if op != want["op"] || !reflect.DeepEqual(got, want) {
					t.Errorf("the request is %s, want %s", request, now.Request)
				}
				return now.Reply, nil
			}))
			numbers := map[string]int64{}
			for _, now = range e.Steps {
				play(t, d, s, now, numbers)
			}
		})
	}
}

// play makes the request of a step and checks what comes of the reply.
func play(t *testing.T, d *userdata.Delegated, s textrt.Store, now step, numbers map[string]int64) {
	t.Helper()
	var r userdata.DelegateRequest
	var reply struct {
		userdata.DelegateGetReply
		Outcome userdata.DelegateOutcome
		Records []userdata.DelegateRecord
		Erased  int64
	}
	if json.Unmarshal(now.Request, &r) != nil || json.Unmarshal(now.Reply, &reply) != nil {
		t.Fatal("a step does not have the form of the contract")
	}
	ctx := t.Context()
	written := func(err error) {
		t.Helper()
		code, _ := plxerr.CodeOf(err)
		if (reply.Outcome == userdata.DelegateOK) != (err == nil) || (reply.Outcome == userdata.DelegateConflict) != (code == plxerr.UserDataConflict) {
			t.Errorf("%s gives %v for the outcome %s", r.Op, err, reply.Outcome)
		}
	}
	switch r.Op {
	case userdata.DelegateGet:
		got := get(t, s, r.Collection, *r.Key)
		if (got.Version != 0) != reply.Found || string(got.Value) != reply.Value || got.Version != numbers[reply.Version] {
			t.Errorf("get gives %+v for %s", got, now.Reply)
		}
	case userdata.DelegatePut:
		version, err := s.Put(ctx, r.Collection, textrt.Record{Key: *r.Key, Value: json.RawMessage(*r.Value), Version: numbers[r.Version]})
		written(err)
		if err == nil {
			numbers[reply.Version] = version
		}
	case userdata.DelegateDelete:
		written(s.Delete(ctx, r.Collection, *r.Key, numbers[r.Version]))
	case userdata.DelegateList:
		got, err := s.List(ctx, r.Collection, r.After, r.Limit)
		if err != nil || len(got) != len(reply.Records) {
			t.Fatalf("list gives %d records: %v", len(got), err)
		}
		for i, want := range reply.Records {
			if got[i].Key != want.Key || string(got[i].Value) != want.Value || got[i].Version != numbers[want.Version] {
				t.Errorf("list gives %+v, want %s", got[i], now.Reply)
			}
		}
	case userdata.DelegateExport:
		if got, err := d.Export(ctx, "o", "a", "vector-person", 1<<20); err != nil || len(got) != len(reply.Records) {
			t.Errorf("export gives %d documents: %v", len(got), err)
		}
	case userdata.DelegateErase:
		if n, err := d.Erase(ctx, "o", "a", "vector-person"); err != nil || n != reply.Erased {
			t.Errorf("erase gives %d: %v", n, err)
		}
	}
}

// Verifies: CHN-017.
// A reply that breaks the contract is refused, whatever is wrong with it,
// and the error does not quote it.
func TestDelegateVectors_Refused_CHN_017(t *testing.T) {
	t.Parallel()
	seen := map[string]bool{}
	for _, v := range readVectors(t).Refused {
		seen[v.Op] = true
		reply := `{"v":1,"found":true,"value":"1","version":"{{1}}"}`
		d, s := vectorStore(t, delegate.TransportFunc(func(context.Context, string, []byte) ([]byte, error) { return []byte(reply), nil }))
		version := get(t, s, notes, "a").Version
		reply = v.Reply
		for _, o := range operations(version) {
			if o.op == v.Op {
				unavailable(t, v.Op+": "+v.Name, o.run(t.Context(), &institution{store: d}, s))
			}
		}
	}
	if len(seen) != 6 {
		t.Errorf("the vectors refuse replies to %d operations, want all six", len(seen))
	}
}
