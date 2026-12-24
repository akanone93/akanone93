// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator_test

import (
	"context"
	"encoding/json"
	"flag"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

var update = flag.Bool("update", false, "rewrite the golden files")

const (
	owner = "org/user-1"
	typed = "S3CRETWORD"
	pin   = "4711"
)

// bank compiles the test project; each change replaces a text in a file.
func bank(t testing.TB, changes ...[3]string) simulator.Project {
	t.Helper()
	files := fstest.MapFS{}
	root := os.DirFS(filepath.Join("testdata", "bank"))
	err := fs.WalkDir(root, ".", func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		data, err := fs.ReadFile(root, path)
		files[path] = &fstest.MapFile{Data: data}
		return err //nolint:wrapcheck // The test's own.
	})
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range changes {
		was := string(files[c[0]].Data)
		if !strings.Contains(was, c[1]) {
			t.Fatalf("%s has no %q", c[0], c[1])
		}
		files[c[0]].Data = []byte(strings.ReplaceAll(was, c[1], c[2]))
	}
	o := compiler.DefaultOptions()
	o.Mode = compiler.Development
	res := compiler.Compile(files, o)
	if res.App == nil {
		for _, d := range res.Diagnostics {
			if d.Severity == plxerr.SeverityError {
				t.Error(d)
			}
		}
		t.Fatal("the bank does not compile")
	}
	p, err := simulator.ProfileOf("")
	if err != nil {
		t.Fatal(err)
	}
	return simulator.Project{Result: res, Environment: "development", Profile: p, Locale: "en", Limits: limits.Defaults()}
}

// clock is a time that a test moves.
type clock struct{ at time.Time }

func newClock() *clock { return &clock{at: time.Date(2026, 12, 23, 9, 0, 0, 0, time.UTC)} }

func (c *clock) now() time.Time { return c.at }

// caller plays one person's session.
type caller struct {
	t        testing.TB
	sessions *simulator.Sessions
	id       string
	seen     simulator.Screen
	screens  []simulator.Screen
}

func dial(t testing.TB, s *simulator.Sessions, p simulator.Project, code string) *caller {
	t.Helper()
	started, err := s.Start(t.Context(), owner, p, code)
	if err != nil {
		t.Fatal(err)
	}
	return &caller{t: t, sessions: s, id: started.ID, seen: started.Screen, screens: []simulator.Screen{started.Screen}}
}

func (c *caller) types(reply string) {
	c.t.Helper()
	now, _, err := c.sessions.Step(c.t.Context(), owner, c.id, reply)
	if err != nil {
		c.t.Fatal(err)
	}
	c.seen, c.screens = now, append(c.screens, now)
}

func (c *caller) sees(texts ...string) {
	c.t.Helper()
	for _, x := range texts {
		absent, not := strings.CutPrefix(x, "!")
		if not == strings.Contains(c.seen.Text, absent) {
			c.t.Errorf("%q does not hold for\n%s", x, c.seen.Text)
		}
	}
}

// Verifies: STU-135, USSD-039, ACT-031.
// A session goes from the dial to its end on the design-time values: each
// screen says what it takes of the operator's room, which page it is of and
// what was left out of it. A PIN step says that the PIN can be seen, and no
// trace holds what was typed for a sensitive field.
func TestSimulatedSessionFromDialToEnd_STU_135(t *testing.T) {
	t.Parallel()
	c := dial(t, simulator.NewSessions(newClock().now), bank(t), "*847#")
	c.sees("Abay Bank", "1. My money", "2. Loans")
	if s := c.seen; s.Encoding != "gsm7" || s.Characters != len(s.Text) || s.Allowed != 182 || s.Prompt != screen.PromptChoice || s.Place != (textrt.Place{}) {
		t.Errorf("home menu: %+v", s)
	}
	c.types("1")
	c.sees("You have Birr 100", "!Only in the app")
	if p := c.seen.Place; p.Plugin != "wallet" || p.Page != "balance" || p.Route != "balance" || !strings.HasSuffix(p.PageID, "11") {
		t.Errorf("place: %+v", p)
	}
	var left []string
	for _, l := range c.seen.LeftOut {
		left = append(left, l.Element+" "+string(l.Reason))
		if !strings.HasPrefix(l.NodeID, "01f0c450-") || (l.Reason == textrt.LeftOutBlocked) != (l.Detail != "") {
			t.Errorf("left out: %+v", l)
		}
	}
	if want := []string{"Icon silent", "Text hidden", "QrCodeView blocked"}; !slices.Equal(left, want) {
		t.Errorf("left out %q, want %q", left, want)
	}
	c.types("1")
	c.sees("Amount")
	c.types(c.seen.Back)
	c.sees("You have Birr 100")
	c.types("1")
	c.types("250")
	c.sees("Word", "can be seen")
	c.types(typed)
	c.sees("Pay now?", "can be seen")
	if !c.seen.Secret() {
		t.Errorf("a PIN step: %+v", c.seen)
	}
	c.types(pin)
	c.sees("It was sent")
	runs := 0
	for _, s := range c.screens {
		for _, run := range s.Traces {
			for _, step := range run.Steps {
				runs++
				all := textrt.TraceText(step.Output)
				for _, v := range step.Inputs {
					all += textrt.TraceText(v)
				}
				if strings.Contains(all, typed) || strings.Contains(all, pin) {
					t.Errorf("the trace of step %s holds a secret", step.ID)
				}
			}
		}
	}
	if runs == 0 {
		t.Error("nothing was traced")
	}
	c.types(c.seen.Home)
	c.types("4") // exit
	if !c.seen.End || c.seen.Back != "" || c.seen.Secret() {
		t.Errorf("the end: %+v", c.seen)
	}
}

// Verifies: STU-135, USSD-015.
// The digits after the short code choose from the first screens, and an
// operator with less room gets shorter screens.
func TestSimulatedDialAndProfile_USSD_015(t *testing.T) {
	t.Parallel()
	p := bank(t)
	p.Profile.Limits.CharsGsm = 40
	c := dial(t, simulator.NewSessions(newClock().now), p, "*847*1#")
	if c.seen.Place.Page != "balance" || c.seen.Allowed != 40 || c.seen.Characters > 40 || !c.seen.More {
		t.Errorf("%+v", c.seen)
	}
	if _, err := simulator.ProfileOf("nobody"); code(err) != plxerr.SimulatorProfileInvalid {
		t.Errorf("an unknown profile: %v", err)
	}
}

func code(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}

// Verifies: STU-135.
// A session belongs to who started it, ends when nobody replies for the
// lifetime of a session, and gives way to the next one of the same person.
func TestSimulatedSessionBelongsToOnePerson_STU_135(t *testing.T) {
	t.Parallel()
	p, now := bank(t), newClock()
	s := simulator.NewSessions(now.now)
	first := dial(t, s, p, "*847#")
	refused := func(who, id string) {
		t.Helper()
		if _, _, err := s.Step(t.Context(), who, id, "1"); code(err) != plxerr.TextSessionUnknown {
			t.Errorf("%s: %v", who, err)
		}
	}
	refused("org/user-2", first.id)
	s.End("org/user-2", first.id)
	first.types("1") // still there
	second := dial(t, s, p, "*847#")
	refused(owner, first.id)
	now.at = now.at.Add(time.Duration(limits.Defaults().Get(limits.UssdSessionLifetime))*time.Millisecond - time.Second)
	second.types("1") // which keeps it for as long again
	now.at = now.at.Add(2 * time.Second)
	second.types("1")
	now.at = now.at.Add(time.Duration(limits.Defaults().Get(limits.UssdSessionLifetime)) * time.Millisecond)
	refused(owner, second.id)
	third := dial(t, s, p, "*847#")
	s.End(owner, third.id)
	refused(owner, third.id)
}

// Verifies: STU-135, USSD-017.
// The limits of a real session hold: the length of a reply and the number of
// screens. A reply that is refused is not repeated in the error.
func TestSimulatedSessionLimits_STU_135(t *testing.T) {
	t.Parallel()
	p := bank(t)
	set, err := limits.Defaults().Tighten(limits.UssdScreensPerSession, limits.ScopeApp, 3)
	if err != nil {
		t.Fatal(err)
	}
	p.Limits = set
	s := simulator.NewSessions(newClock().now)
	c := dial(t, s, p, "*847#")
	long := strings.Repeat("7", int(set.Get(limits.UssdInputChars))+1)
	if _, _, err := s.Step(t.Context(), owner, c.id, long); code(err) != plxerr.LimitExceeded || strings.Contains(err.Error(), "777") {
		t.Errorf("a long reply: %v", err)
	}
	c.types("1")
	c.types("1")
	c.types("250")
	if !c.seen.End {
		t.Errorf("after the last screen: %+v", c.seen)
	}
}

// Verifies: STU-135, DAT-080.
// A session never leaves the process: an operation succeeds without asking
// its API, and the graph goes on.
func TestSimulatedSessionOnMocksOnly_DAT_080(t *testing.T) {
	t.Parallel()
	p := bank(t,
		[3]string{"plugins/wallet/plugin.json", `"path": "/v1/balance"`, `"path": "/v1/balance", "operations": {"touch": {"method": "POST", "path": "/v1/touch"}}`},
		[3]string{"plugins/wallet/pages/balance.page.json", `"action": "navigate",`, `"action": "apiCall", "input": {"operation": "balance.touch"}, "next": "then"}, {"id": "then", "action": "navigate",`},
	)
	c := dial(t, simulator.NewSessions(newClock().now), p, "*847*1*1#")
	c.sees("Amount")
	// The one problem is the QR code of the page on the way.
	if want := []string{plxerr.ChannelElementRefused.String()}; !slices.Equal(c.seen.Problems, want) {
		t.Errorf("problems: %v", c.seen.Problems)
	}
	var calls []string
	for _, run := range c.seen.Traces {
		for _, step := range run.Steps {
			calls = append(calls, step.Action+" "+string(step.Status))
		}
	}
	if !slices.Contains(calls, "apiCall ok") {
		t.Errorf("steps: %q", calls)
	}
}

// Verifies: CHN-029, STU-149.
// The comparison of two versions lists every page reached from the home
// menu, marks what changed and is the same each time.
func TestCompareVersions_CHN_029(t *testing.T) {
	t.Parallel()
	before := bank(t)
	after := bank(t,
		[3]string{"plugins/wallet/pages/balance.page.json", "You have ", "Your balance is "},
		[3]string{"plugins/loans/plugin.json", `"enabled": true`, `"enabled": false`},
	)
	var first []byte
	for range 2 {
		diff, ok, err := simulator.Compare(t.Context(), &before, &after)
		if err != nil || !ok || diff.Truncated {
			t.Fatalf("%v %v %+v", ok, err, diff)
		}
		got, err := json.MarshalIndent(diff, "", "  ")
		if err != nil {
			t.Fatal(err)
		}
		if first != nil && string(got) != string(first) {
			t.Error("the comparison is not the same twice")
		}
		first = got
	}
	golden := filepath.Join("testdata", "compare.golden.json")
	if *update {
		if err := os.WriteFile(golden, append(first, '\n'), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(golden)
	if err != nil {
		t.Fatal(err)
	}
	if string(want) != string(first)+"\n" {
		t.Errorf("the comparison differs from %s; run the test with -update and look at the change:\n%s", golden, first)
	}
}

// Verifies: CHN-029.
// A first release has nothing to compare with, an app that is not on the
// channel has no screens, and a comparison stops with its context.
func TestCompareWithNothing_CHN_029(t *testing.T) {
	t.Parallel()
	p := bank(t)
	diff, ok, err := simulator.Compare(t.Context(), nil, &p)
	if err != nil || !ok || slices.ContainsFunc(diff.Pages, func(d simulator.PageDiff) bool { return d.Change != simulator.ChangeAdded }) {
		t.Errorf("first release: %v %v %+v", ok, err, diff)
	}
	off := bank(t,
		[3]string{"plugins/wallet/plugin.json", `"enabled": true`, `"enabled": false`},
		[3]string{"plugins/loans/plugin.json", `"enabled": true`, `"enabled": false`},
	)
	if diff, ok, err = simulator.Compare(t.Context(), &off, &off); err != nil || ok || len(diff.Pages) != 0 {
		t.Errorf("off the channel: %v %v %+v", ok, err, diff)
	}
	ended, cancel := context.WithCancel(t.Context())
	cancel()
	if _, _, err := simulator.Compare(ended, &p, &p); err == nil {
		t.Error("a comparison went on after its context")
	}
}
