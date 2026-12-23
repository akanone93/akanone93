// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	authtest "github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
)

// number is somebody the institution does not know.
const number = "+251911234567"

// institution is a storage delegate and the store in front of it. A test
// tightens the limits and changes the transport before it uses the store.
type institution struct {
	server    *delegatetest.Server
	transport delegate.Transport
	limits    limits.Set
	store     *userdata.Delegated
}

func newInstitution(t *testing.T, o delegatetest.Options) *institution {
	t.Helper()
	server, err := delegatetest.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	i := &institution{server: server, limits: limits.Defaults()}
	if i.transport, err = server.Transport(10*time.Second, i.limits.Get(limits.UserDataDelegateResponseBytes)); err != nil {
		t.Fatal(err)
	}
	i.store, err = userdata.NewDelegated(userdata.DelegatedOptions{Delegates: i.delegatesOf("production"), Limits: i.limitsOf})
	if err != nil {
		t.Fatal(err)
	}
	return i
}

// delegatesOf names the institution as the delegate of two environments of
// every app, the first of which has the given ID.
func (i *institution) delegatesOf(production string) userdata.DelegatesFunc {
	return func(_ context.Context, _, app string) ([]userdata.Delegate, error) {
		return []userdata.Delegate{
			{EnvironmentID: production, App: "com.example." + app, Environment: "live", Transport: i.transport},
			{EnvironmentID: "development", App: "com.example." + app, Environment: "test", Transport: i.transport},
		}, nil
	}
}

func (i *institution) limitsOf(context.Context, string, string) (limits.Set, error) {
	return i.limits, nil
}

func (i *institution) rig() *rig {
	return &rig{
		organization: "acme", app: "bank", second: "shop",
		production: "production", development: "development", elsewhere: "production",
		open: i.store.For, tick: func(time.Duration) {}, tighten: i.tighten,
	}
}

// anna returns the records of a person in the production environment.
func (i *institution) anna(t *testing.T) textrt.Store {
	t.Helper()
	return i.rig().of(t, anna)
}

// tighten lowers a limit.
func (i *institution) tighten(t *testing.T, key limits.Key, value int64) {
	t.Helper()
	set, err := i.limits.Tighten(key, limits.ScopeOrganization, value)
	if err != nil {
		t.Fatal(err)
	}
	i.limits = set
}

// function is the delegate as a Plux Function: the same contract without HTTP.
func function(s *delegatetest.Server) delegate.Transport {
	return delegate.TransportFunc(func(_ context.Context, _ string, request []byte) ([]byte, error) {
		reply, err := s.Answer(request)
		if err != nil {
			return nil, err //nolint:wrapcheck // a test
		}
		return json.Marshal(reply) //nolint:wrapcheck // a test
	})
}

// says answers every request with a text.
func says(reply string) delegate.Transport {
	return delegate.TransportFunc(func(context.Context, string, []byte) ([]byte, error) { return []byte(reply), nil })
}

// unavailable checks the error of a delegate that failed: its code, and that
// it tells nothing about the person, the record or the reply.
func unavailable(t *testing.T, name string, err error) {
	t.Helper()
	if code, _ := plxerr.CodeOf(err); code != plxerr.UserDataDelegateFailed {
		t.Errorf("%s: the error is not USER_DATA_DELEGATE_FAILED", name)
	}
	if err == nil {
		return
	}
	for _, secret := range []string{anna, number, "record-key", "record-value", "SECRET"} {
		if strings.Contains(err.Error(), secret) {
			t.Errorf("%s: the error holds something secret", name)
		}
	}
}

// operation is one use of a store, and the operation of the contract it needs.
type operation struct {
	op  string
	run func(context.Context, *institution, textrt.Store) error
}

// operations are about the record a, whose version the delegate calls
// {{1}}, as the vectors say.
func operations(version int64) []operation {
	return []operation{
		{userdata.DelegateGet, func(ctx context.Context, _ *institution, s textrt.Store) error {
			_, err := s.Get(ctx, notes, "a")
			return err //nolint:wrapcheck // a test
		}},
		{userdata.DelegateList, func(ctx context.Context, _ *institution, s textrt.Store) error {
			_, err := s.List(ctx, notes, "a", 2)
			return err //nolint:wrapcheck // a test
		}},
		{userdata.DelegatePut, func(ctx context.Context, _ *institution, s textrt.Store) error {
			_, err := s.Put(ctx, notes, textrt.Record{Key: "a", Value: json.RawMessage(`"record-value"`), Version: version})
			return err //nolint:wrapcheck // a test
		}},
		{userdata.DelegateDelete, func(ctx context.Context, _ *institution, s textrt.Store) error {
			return s.Delete(ctx, notes, "a", version) //nolint:wrapcheck // a test
		}},
		{userdata.DelegateExport, func(ctx context.Context, i *institution, _ textrt.Store) error {
			_, err := i.store.Export(ctx, "acme", "bank", anna, 1<<20)
			return err //nolint:wrapcheck // a test
		}},
		{userdata.DelegateErase, func(ctx context.Context, i *institution, _ textrt.Store) error {
			_, err := i.store.Erase(ctx, "acme", "bank", anna)
			return err //nolint:wrapcheck // a test
		}},
	}
}

// Verifies: CHN-017.
// No status, no redirect, nothing that is not a reply and nothing too large
// is taken for an answer, and none of them is asked for again.
func TestDelegate_BrokenAnswers_CHN_017(t *testing.T) {
	t.Parallel()
	i := newInstitution(t, delegatetest.Options{})
	s := i.anna(t)
	version := put(t, s, "a", `"record-value"`, 0)
	large := `{"v":1,"found":false,"records":[],"outcome":"ok","version":"x","erased":1,"SECRET":"` + strings.Repeat("x", 256<<10) + `"}`
	for name, fault := range map[string]authtest.Fault{
		"huge":       authtest.Body(large),
		"a status":   authtest.Status(http.StatusInternalServerError, "SECRET"),
		"no content": authtest.Status(http.StatusNoContent, ""),
		"a redirect": authtest.Redirect(i.server.Endpoint() + "?SECRET"),
		"not HTTP":   authtest.Raw("HTTP/1.1 SECRET\r\n\r\n"),
		"cut off":    authtest.Raw("HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n{\"SECRET"),
	} {
		for _, o := range operations(version) {
			// An export and an erasure go to both environments.
			want := 1
			if o.op == userdata.DelegateExport || o.op == userdata.DelegateErase {
				want = 2
			}
			i.server.Script(o.op, slices.Repeat([]authtest.Fault{fault}, want)...)
			before := len(i.server.Requests(o.op))
			unavailable(t, o.op+": "+name, o.run(t.Context(), i, s))
			if sent := len(i.server.Requests(o.op)) - before; sent != want {
				t.Errorf("%s: %s: %d requests, want %d", o.op, name, sent, want)
			}
		}
	}
	i.transport = says(large)
	for _, o := range operations(version) {
		unavailable(t, o.op+": a large reply of a function", o.run(t.Context(), i, s))
	}
}

// Verifies: CHN-017.
// A delegate that hangs costs a session no more than
// userData.delegateTimeout, and an ended call is given up.
func TestDelegate_Timeout_CHN_017(t *testing.T) {
	t.Parallel()
	i := newInstitution(t, delegatetest.Options{})
	s := i.anna(t)
	version := put(t, s, "a", `"record-value"`, 0)
	i.tighten(t, limits.UserDataDelegateTimeout, 50)
	for _, o := range operations(version) {
		i.server.Script(o.op, authtest.Hang(), authtest.Hang())
		before, began := len(i.server.Requests(o.op)), time.Now()
		err := o.run(t.Context(), i, s)
		unavailable(t, o.op, err)
		if !errors.Is(err, context.DeadlineExceeded) || time.Since(began) > 5*time.Second {
			t.Errorf("%s: the call does not end at its timeout", o.op)
		}
		if n := len(i.server.Requests(o.op)) - before; n > 2 {
			t.Errorf("%s: %d requests after a timeout", o.op, n)
		}
	}
	ended, end := context.WithCancel(t.Context())
	end()
	_, err := s.Get(ended, notes, "a")
	unavailable(t, "an ended session", err)
}

// Verifies: CHN-017, CHN-031.
// When the connection breaks before an answer, reads and writes that name a
// version are sent once more, with the same ID. A new record and an erasure
// are not.
func TestDelegate_Repeats_CHN_031(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		op      string
		repeats bool
	}{
		{userdata.DelegateGet, true},
		{userdata.DelegateList, true},
		{userdata.DelegateExport, true},
		{userdata.DelegatePut, true},
		{userdata.DelegateDelete, true},
		{userdata.DelegateErase, false},
	} {
		t.Run(tc.op, func(t *testing.T) {
			t.Parallel()
			i := newInstitution(t, delegatetest.Options{})
			s := i.anna(t)
			version := put(t, s, "a", `"record-value"`, 0)
			before := len(i.server.Requests(tc.op))
			i.server.Script(tc.op, authtest.Drop())
			o := operations(version)
			err := o[slices.IndexFunc(o, func(o operation) bool { return o.op == tc.op })].run(t.Context(), i, s)
			if !tc.repeats {
				unavailable(t, tc.op, err)
				return
			}
			if err != nil {
				t.Fatalf("the second attempt fails: %v", err)
			}
			sent := i.server.Requests(tc.op)[before:]
			if len(sent) < 2 || string(sent[0]) != string(sent[1]) {
				t.Error("the second request is not the first one again")
			}
		})
	}
	i := newInstitution(t, delegatetest.Options{})
	i.server.Script(userdata.DelegatePut, authtest.Drop())
	_, err := i.anna(t).Put(t.Context(), notes, textrt.Record{Key: "record-key", Value: json.RawMessage(`"record-value"`)})
	unavailable(t, "a new record", err)
	if n := len(i.server.Requests(userdata.DelegatePut)); n != 1 {
		t.Errorf("a new record is sent %d times", n)
	}
}

// loses does the work of a request and drops the first answer to it.
func (i *institution) loses(lost *sync.Map) authtest.Fault {
	return func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		reply, _ := i.server.Answer(body)
		if _, again := lost.LoadOrStore(string(body), true); !again {
			authtest.Drop()(w, r)
		}
		_ = json.NewEncoder(w).Encode(reply)
	}
}

// Verifies: CHN-031.
// A write whose answer was lost succeeds when it is sent again. When somebody
// else has written in between, nobody can tell whether it was done, and that
// is not called a conflict: the session would do it twice.
func TestDelegate_LostAnswer_CHN_031(t *testing.T) {
	t.Parallel()
	i := newInstitution(t, delegatetest.Options{})
	s := i.anna(t)
	version := put(t, s, "a", `1`, 0)
	i.server.Script(userdata.DelegatePut, i.loses(&sync.Map{}))
	version = put(t, s, "a", `2`, version)
	if r := get(t, s, notes, "a"); string(r.Value) != `2` || r.Version != version {
		t.Errorf("the record is %+v", r)
	}
	i.server.Script(userdata.DelegateDelete, i.loses(&sync.Map{}))
	if err := s.Delete(t.Context(), notes, "a", version); err != nil {
		t.Errorf("a deletion whose answer was lost: %v", err)
	}

	for op, run := range map[string]func(version int64) error{
		userdata.DelegatePut: func(version int64) error {
			_, err := s.Put(t.Context(), notes, textrt.Record{Key: "a", Value: json.RawMessage(`2`), Version: version})
			return err //nolint:wrapcheck // a test
		},
		userdata.DelegateDelete: func(version int64) error { return s.Delete(t.Context(), notes, "a", version) }, //nolint:wrapcheck // a test
	} {
		version := put(t, s, "a", `1`, 0)
		i.server.Script(op, func(w http.ResponseWriter, r *http.Request) {
			body, _ := io.ReadAll(r.Body)
			_, _ = i.server.Answer(body)
			other := i.anna(t)
			was, _ := other.Get(context.Background(), notes, "a")
			_, _ = other.Put(context.Background(), notes, textrt.Record{Key: "a", Value: json.RawMessage(`3`), Version: was.Version})
			authtest.Drop()(w, r)
		})
		unavailable(t, op+" with another one behind it", run(version))
		was := get(t, s, notes, "a")
		if string(was.Value) != `3` {
			t.Errorf("%s: the record is %s", op, was.Value)
		}
		if err := s.Delete(t.Context(), notes, "a", was.Version); err != nil {
			t.Fatal(err)
		}
	}
}

// Verifies: CHN-031.
// Many writers count in one record while answers get lost on the way. No
// confirmed step is missing, and none is there twice.
func TestDelegate_Counting_CHN_031(t *testing.T) {
	t.Parallel()
	ctx := t.Context()
	i := newInstitution(t, delegatetest.Options{})
	put(t, i.anna(t), "count", `0`, 0)
	var lost sync.Map
	var confirmed, unknown atomic.Int64
	const steps = 4
	won, codes := race(func(int) error {
		s := i.anna(t)
		for range steps {
			i.server.Script(userdata.DelegatePut, i.loses(&lost))
			for again := true; again; {
				was, err := s.Get(ctx, notes, "count")
				if err != nil {
					return err //nolint:wrapcheck // a test
				}
				n, err := strconv.Atoi(string(was.Value))
				if err != nil {
					return err //nolint:wrapcheck // a test
				}
				was.Value = json.RawMessage(strconv.Itoa(n + 1))
				_, err = s.Put(ctx, notes, was)
				code, _ := plxerr.CodeOf(err)
				switch {
				case err == nil:
					confirmed.Add(1)
				case code == plxerr.UserDataDelegateFailed:
					unknown.Add(1)
				case code != plxerr.UserDataConflict:
					return err //nolint:wrapcheck // a test
				}
				again = code == plxerr.UserDataConflict
			}
		}
		return nil
	})
	if won != writers || confirmed.Load()+unknown.Load() != writers*steps || confirmed.Load() == 0 {
		t.Fatalf("%d writers finish with %d steps confirmed and %d unknown, the others got %v", won, confirmed.Load(), unknown.Load(), codes)
	}
	n, err := strconv.ParseInt(string(get(t, i.anna(t), notes, "count").Value), 10, 64)
	if err != nil || n < confirmed.Load() || n > confirmed.Load()+unknown.Load() {
		t.Errorf("the count is %d after %d confirmed steps and %d unknown ones", n, confirmed.Load(), unknown.Load())
	}
}

// Verifies: CHN-031.
// A version is good in another process and after the store has forgotten it,
// and the number of an old one is a conflict there as well.
func TestDelegate_Versions_CHN_031(t *testing.T) {
	t.Parallel()
	ctx := t.Context()
	i := newInstitution(t, delegatetest.Options{})
	s := i.anna(t)
	first := put(t, s, "k", `1`, 0)
	second := put(t, i.anna(t), "k", `2`, first)
	if got := get(t, i.anna(t), notes, "k"); got.Version != second || second == first || second <= 0 {
		t.Errorf("the version is %d, want %d", got.Version, second)
	}
	// The first store has only the old version at hand.
	third := put(t, s, "k", `3`, second)
	_, err := i.anna(t).Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`4`), Version: second})
	wantCode(t, err, plxerr.UserDataConflict)
	wantCode(t, i.anna(t).Delete(ctx, notes, "k", second), plxerr.UserDataConflict)
	_, err = i.anna(t).Put(ctx, notes, textrt.Record{Key: "none", Value: json.RawMessage(`4`), Version: second})
	wantCode(t, err, plxerr.UserDataConflict)

	i.transport = function(i.server)
	for n := range 1100 {
		put(t, s, fmt.Sprintf("many-%04d", n), `1`, 0)
	}
	fourth := put(t, s, "k", `4`, third)
	if err := i.anna(t).Delete(ctx, notes, "k", fourth); err != nil {
		t.Errorf("deleting in another process: %v", err)
	}
	if r := get(t, s, notes, "k"); r.Version != 0 {
		t.Error("the record is still there")
	}
}

// Verifies: CHN-017, CHN-018.
// A person the institution does not know is named by the number, one it knows
// by its own identity alone, and there is no store for nobody.
func TestDelegate_Person_CHN_017(t *testing.T) {
	t.Parallel()
	i := newInstitution(t, delegatetest.Options{})
	open := func(user, number string) (textrt.Store, error) {
		return i.store.For(userdata.Scope{Organization: "acme", App: "bank", Environment: "production", User: user, Number: number})
	}
	for want, who := range map[string][2]string{`{"userId":"` + anna + `"}`: {anna, number}, `{"msisdn":"` + number + `"}`: {"", number}} {
		s, err := open(who[0], who[1])
		if err != nil {
			t.Fatal(err)
		}
		if r := get(t, s, notes, "k"); r.Version != 0 {
			t.Error("the two have a record in common")
		}
		put(t, s, "k", `1`, 0)
		sent := i.server.Requests(userdata.DelegatePut)
		var request struct {
			App, Environment string
			Person           json.RawMessage
		}
		if err := json.Unmarshal(sent[len(sent)-1], &request); err != nil {
			t.Fatal(err)
		}
		if string(request.Person) != want || request.App != "com.example.bank" || request.Environment != "live" {
			t.Error("the request does not name the person, the app and the environment as the institution knows them")
		}
	}
	if _, err := open("", ""); err == nil {
		t.Error("there is a store for nobody")
	}
}

// Verifies: CHN-017.
// What the institution refuses to keep is over a quota, and what JSON would
// change on the way is not sent.
func TestDelegate_Refusals_CHN_017(t *testing.T) {
	t.Parallel()
	ctx := t.Context()
	i := newInstitution(t, delegatetest.Options{MaxRecords: 1})
	s := i.anna(t)
	v := put(t, s, "k", `1`, 0)
	put(t, s, "k", `2`, v)
	_, err := s.Put(ctx, notes, textrt.Record{Key: "l", Value: json.RawMessage(`1`)})
	wantCode(t, err, plxerr.UserDataQuotaExceeded)
	before := len(i.server.Requests(userdata.DelegatePut))
	for name, r := range map[string]textrt.Record{
		"a key": {Key: "\xff", Value: json.RawMessage(`1`)}, "a value": {Key: "m", Value: json.RawMessage("\"\xff\"")}, "no JSON": {Key: "m", Value: json.RawMessage(`{`)},
	} {
		_, err := s.Put(ctx, notes, r)
		if code, _ := plxerr.CodeOf(err); code != plxerr.InvalidFormat {
			t.Errorf("%s that is not text is sent", name)
		}
	}
	if len(i.server.Requests(userdata.DelegatePut)) != before {
		t.Error("a record that is not text is sent")
	}

	for name, s := range map[string]func() (textrt.Store, error){
		"an environment without a delegate": func() (textrt.Store, error) {
			return i.store.For(userdata.Scope{Organization: "acme", App: "bank", Environment: "staging", User: anna})
		},
		"a delegate without a way to it": func() (textrt.Store, error) {
			i.transport = nil
			return i.store.For(userdata.Scope{Organization: "acme", App: "bank", Environment: "production", User: anna})
		},
	} {
		s, err := s()
		if err != nil {
			t.Fatal(err)
		}
		_, err = s.Get(ctx, notes, "k")
		unavailable(t, name, err)
		_, err = s.List(ctx, notes, "", 1)
		unavailable(t, name, err)
		_, err = s.Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`1`)})
		unavailable(t, name, err)
		unavailable(t, name, s.Delete(ctx, notes, "k", 1))
	}
	_, err = i.store.Erase(ctx, "acme", "bank", anna)
	unavailable(t, "an erasure without a way to the delegate", err)
}

// Verifies: CHN-017.
// A store that cannot learn its delegate or its limits says so, and one
// without its parts is not made.
func TestDelegate_Configuration_CHN_017(t *testing.T) {
	t.Parallel()
	down := errors.New("the registry is down")
	delegates := func(context.Context, string, string) ([]userdata.Delegate, error) {
		return []userdata.Delegate{{EnvironmentID: "e", Transport: says(`{"v":1,"found":false}`)}}, nil
	}
	defaults := func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil }
	for name, o := range map[string]userdata.DelegatedOptions{
		"delegates": {Limits: defaults, Delegates: func(context.Context, string, string) ([]userdata.Delegate, error) { return nil, down }},
		"limits":    {Delegates: delegates, Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Set{}, down }},
	} {
		d, err := userdata.NewDelegated(o)
		if err != nil {
			t.Fatal(err)
		}
		s, err := d.For(userdata.Scope{App: "a", Environment: "e", User: anna})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := s.Get(t.Context(), notes, "k"); !errors.Is(err, down) {
			t.Errorf("without %s the error is %v", name, err)
		}
		if _, err := d.Export(t.Context(), "o", "a", anna, 1); !errors.Is(err, down) {
			t.Errorf("without %s an export gives %v", name, err)
		}
	}
	for name, o := range map[string]userdata.DelegatedOptions{"delegates": {Limits: defaults}, "limits": {Delegates: delegates}} {
		if _, err := userdata.NewDelegated(o); err == nil {
			t.Errorf("a store without %s is made", name)
		}
	}
}

// Verifies: SEC-162, CHN-017.
// A request about a person goes to every environment of the app and stops at
// the budget. A delegate that fails does not hide what another one erased.
func TestDelegated_ExportAndErase_CHN_017(t *testing.T) {
	t.Parallel()
	ctx := t.Context()
	i := newInstitution(t, delegatetest.Options{PageRecords: 2})
	r := i.rig()
	for n := range 5 {
		put(t, r.of(t, anna), fmt.Sprint(n), fmt.Sprintf(`{"n":%d}`, n), 0)
	}
	put(t, r.in(t, "bank", "development", anna), "d", `1.0`, 0)
	put(t, r.of(t, ben), "b", `1`, 0)
	put(t, r.in(t, "shop", "production", anna), "s", `1`, 0)

	documents, err := i.store.Export(ctx, "acme", "bank", anna, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	var got []string
	for _, d := range documents {
		var document struct {
			EnvironmentID, Collection, Key, Version string
			Value                                   json.RawMessage
		}
		if err := json.Unmarshal(d, &document); err != nil || document.Collection != notes || document.Version == "" {
			t.Fatal("a document lacks a member", err)
		}
		got = append(got, document.EnvironmentID+" "+document.Key+" "+string(document.Value))
	}
	want := `production 0 {"n":0},production 1 {"n":1},production 2 {"n":2},production 3 {"n":3},production 4 {"n":4},development d 1.0`
	if strings.Join(got, ",") != want {
		t.Errorf("the export is %v", got)
	}
	before := len(i.server.Requests(userdata.DelegateExport))
	if documents, err = i.store.Export(ctx, "acme", "bank", anna, 1); err != nil || len(documents) != 2 {
		t.Errorf("over the budget there are %d documents: %v", len(documents), err)
	}
	if n := len(i.server.Requests(userdata.DelegateExport)) - before; n != 1 {
		t.Errorf("over the budget the delegates are asked %d times", n)
	}

	i.server.Script(userdata.DelegateErase, authtest.Status(http.StatusServiceUnavailable, ""))
	n, err := i.store.Erase(ctx, "acme", "bank", anna)
	unavailable(t, "an erasure that failed for production", err)
	if n != 1 {
		t.Errorf("the erasure counts %d records, want that of development", n)
	}
	for _, want := range []int64{5, 0} {
		if n, err := i.store.Erase(ctx, "acme", "bank", anna); err != nil || n != want {
			t.Errorf("the erasure counts %d records, want %d: %v", n, want, err)
		}
	}
	if keys(t, r.of(t, anna), "", 9) != "" || keys(t, r.of(t, ben), "", 9) != "b" || keys(t, r.in(t, "shop", "production", anna), "", 9) != "s" {
		t.Error("the erasure left a record of the person or took one of somebody else")
	}
	if _, err := i.store.Export(ctx, "acme", "bank", "", 1); err == nil {
		t.Error("an export of nobody succeeds")
	}
}
