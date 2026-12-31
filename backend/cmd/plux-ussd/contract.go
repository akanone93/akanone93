// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"log/slog"
	"net"
	"net/http"
	"net/netip"
	"runtime"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/africastalking"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
)

const contractUsage = "Usage: plux ussd adapters test --profile id --config connection.json [--secrets-file path|-] [--msisdn number] [--code *847#] [--listen address] [--wait 2m] [--send] [--report file] [--json]\n\n" +
	"Runs the adapter contract suite against a sandbox or live provider. The command serves the connection here: a provider that\n" +
	"calls over HTTP must reach --listen (through a tunnel, with its address among the file's networks), and SMPP binds from here.\n" +
	"You play the person on the provider's simulator or a test phone, as the command says. The simulator profile plays itself.\n" +
	"--send also makes the declared push, SMS and SIM-swap calls to the test number. Exit code 1 when a case fails."

// contractInput gathers the flags of adapters test.
type contractInput struct {
	profile, config, secretsFile, msisdn, code, listen, report string
	wait                                                       time.Duration
	send, json                                                 bool
}

// caseResult is one line of the report.
type caseResult struct {
	Name   string `json:"name"`
	Result string `json:"result"` // "pass", "fail" or "skip"
	Detail string `json:"detail,omitempty"`
}

type contractReport struct {
	Profile string       `json:"profile"`
	Passed  bool         `json:"passed"`
	Cases   []caseResult `json:"cases"`
}

// contract runs the contract suite as a plain program (CLI-011). It
// prints no secret and no number.
func (t tool) contract(args []string) int {
	const cmd = "ussd adapters test"
	var in contractInput
	set := flag.NewFlagSet(cmd, flag.ContinueOnError)
	set.StringVar(&in.profile, "profile", "", "the gateway profile `id`")
	set.StringVar(&in.config, "config", "", "the connection's JSON `file`")
	set.StringVar(&in.secretsFile, "secrets-file", "", "a JSON `file` of secrets, or - for stdin")
	set.StringVar(&in.msisdn, "msisdn", "", "the test phone's `number` in E.164 (default the suite's, for the simulator)")
	set.StringVar(&in.code, "code", adaptertest.Code, "what the test phone dials")
	set.StringVar(&in.listen, "listen", "127.0.0.1:8087", "the `address` the provider's requests reach")
	set.DurationVar(&in.wait, "wait", 2*time.Minute, "how long each step may take")
	set.BoolVar(&in.send, "send", false, "make the declared calls that reach the test number")
	set.StringVar(&in.report, "report", "", "write the report as JSON to this `file`")
	set.BoolVar(&in.json, "json", false, "print the report as JSON on stdout")
	if _, code, ok := cliio.Parse(set, args, t.stderr, contractUsage, 0); !ok {
		return code
	}
	p, conn, err := t.contractConnection(in)
	if err != nil {
		return t.fail(cmd, err)
	}
	report := t.runContract(p, conn, in)
	var text strings.Builder
	for _, c := range report.Cases {
		fmt.Fprintf(&text, "%s\t%s", strings.ToUpper(c.Result), c.Name)
		if c.Detail != "" {
			text.WriteString("\t" + c.Detail)
		}
		text.WriteString("\n")
	}
	if in.report != "" {
		b, err := json.MarshalIndent(report, "", "  ")
		if err != nil {
			return t.fail(cmd, err)
		}
		if err := cliio.WriteFile(in.report, append(b, '\n')); err != nil {
			return t.fail(cmd, err)
		}
	}
	code := t.emit(in.json, report, text.String())
	if !report.Passed {
		return cliio.ExitFailed
	}
	return code
}

// contractConnection reads the profile and the connection and checks them.
func (t tool) contractConnection(in contractInput) (profile.Profile, cliio.Connection, error) {
	var none profile.Profile
	if in.profile == "" {
		return none, cliio.Connection{}, cliio.UsageError("pass --profile")
	}
	p, err := profile.Lookup(in.profile)
	if err != nil {
		return none, cliio.Connection{}, cliio.UsageError(err.Error())
	}
	conn, err := cliio.ReadConnection(t.stdin, in.config, in.secretsFile)
	if err != nil {
		return none, conn, err //nolint:wrapcheck // the shared helper names the file or the input
	}
	if p.Kind != "simulator" {
		if in.msisdn == "" {
			return none, conn, cliio.UsageError("pass --msisdn with the test phone's number")
		}
		if err := profile.Validate(p, conn.Values, conn.Secrets); err != nil {
			return none, conn, cliio.UsageError(err.Error())
		}
	}
	return p, conn, nil
}

// openConnection builds the adapter of a connection as the server does.
func (t tool) openConnection(p profile.Profile, conn cliio.Connection) (adapter.Adapter, error) {
	cfg := adapter.Config{ID: "contract", Values: conn.Values, Secrets: conn.Secrets, Client: t.httpClient, Logger: slog.New(slog.DiscardHandler), Now: time.Now}
	for _, n := range conn.Networks {
		prefix, err := netip.ParsePrefix(n)
		if err != nil {
			return nil, errors.New("a network is not a CIDR range")
		}
		cfg.Networks = append(cfg.Networks, prefix)
	}
	switch p.Kind {
	case "simulator":
		return sim.New(cfg), nil
	case "africastalking":
		return africastalking.New(cfg, africastalking.Options{}) //nolint:wrapcheck // a domain error
	case "http":
		return httpgw.New(cfg, httpgw.Options{Profile: p, Limits: limits.Defaults(), PathSecret: conn.Secrets["pathSecret"]}) //nolint:wrapcheck // a domain error
	case "smpp":
		params, err := smpp.ParamsFromProfile(p, conn.Values, conn.Secrets)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return smpp.New(cfg, params, limits.Defaults()) //nolint:wrapcheck // a domain error
	}
	return nil, fmt.Errorf("the profile %s is of a kind this command does not know", p.ID)
}

// tells reports whether the connection's operator tells of ended sessions.
func tells(p profile.Profile, conn cliio.Connection, k adapter.EventKind) bool {
	switch {
	case p.Kind == "simulator":
		return true
	case p.Kind == "smpp":
		return p.Value(conn.Values, map[adapter.EventKind]string{adapter.EventEnd: "opEnd", adapter.EventAbort: "opAbort"}[k]) != ""
	case p.HTTP == nil:
		return false
	}
	m, err := p.Mapping(conn.Values)
	if err != nil {
		return false
	}
	if k == adapter.EventEnd {
		return m.Events.End != "" || m.EndPath != ""
	}
	return m.Events.Abort != ""
}

// recorder is the adaptertest.R of one case outside a test. Like a test, a
// case runs in its own goroutine, which Fatalf and Skip end.
type recorder struct{ result, detail string }

func (*recorder) Helper() {}

func (r *recorder) Errorf(format string, args ...any) {
	if r.result != "fail" {
		r.result, r.detail = "fail", fmt.Sprintf(format, args...)
	}
}

func (r *recorder) Fatalf(format string, args ...any) {
	r.Errorf(format, args...)
	runtime.Goexit()
}

func (r *recorder) Skip(args ...any) {
	r.result, r.detail = "skip", strings.TrimSpace(fmt.Sprintln(args...))
	runtime.Goexit()
}

// runContract runs every case on a connection of its own.
func (t tool) runContract(p profile.Profile, conn cliio.Connection, in contractInput) contractReport {
	msisdn := cmp.Or(in.msisdn, adaptertest.MSISDN)
	subject := adaptertest.Subject{MSISDN: msisdn, Code: in.code, NoRepeat: true, Send: in.send || p.Kind == "simulator", Strict: true}
	ready := adaptertest.Case{Name: "ready", Run: func(r adaptertest.R, open adaptertest.Open) {
		if _, _, err := open(&adaptertest.Handler{}); err != nil {
			r.Fatalf("%v", err)
		}
	}}
	report := contractReport{Profile: p.ID, Passed: true}
	for _, c := range slices.Insert(adaptertest.Cases(subject), 0, ready) {
		rec := &recorder{result: "pass"}
		var closers []func()
		done := make(chan struct{})
		go func() {
			defer close(done)
			c.Run(rec, func(h *adaptertest.Handler) (adapter.Adapter, adaptertest.Operator, error) {
				a, o, closer, err := t.serveConnection(p, conn, in, subject, h)
				if closer != nil {
					closers = append(closers, closer)
				}
				return a, o, err
			})
		}()
		<-done
		for _, closer := range closers {
			closer()
		}
		report.Passed = report.Passed && rec.result != "fail"
		report.Cases = append(report.Cases, caseResult{Name: c.Name, Result: rec.result, Detail: rec.detail})
	}
	return report
}

// serveConnection opens the connection, serves h and waits until it is ready.
// The closer ends all of it.
func (t tool) serveConnection(p profile.Profile, conn cliio.Connection, in contractInput, subject adaptertest.Subject, h *adaptertest.Handler) (adapter.Adapter, adaptertest.Operator, func(), error) {
	a, err := t.openConnection(p, conn)
	if err != nil {
		return nil, nil, nil, err
	}
	if s, ok := a.(*sim.Adapter); ok {
		s.Attach(h)
		return a, &simOperator{sim: s, subject: subject, wait: in.wait}, nil, nil
	}
	ctx, cancel := context.WithCancel(context.Background())
	ran := make(chan error, 1)
	go func() { ran <- a.Run(ctx, h) }()
	var server *http.Server
	served := make(chan struct{})
	closer := func() {
		if server != nil {
			// The listener is free once Serve has returned.
			_ = server.Close()
			<-served
		}
		cancel()
		<-ran
	}
	if called, ok := a.(adapter.Served); ok {
		l, err := (&net.ListenConfig{}).Listen(ctx, "tcp", in.listen)
		if err != nil {
			return nil, nil, closer, fmt.Errorf("listen: %w", err)
		}
		server = &http.Server{Handler: called.HTTPHandler(h), ReadHeaderTimeout: 10 * time.Second}
		go func() {
			defer close(served)
			_ = server.Serve(l)
		}()
		_, _ = fmt.Fprintf(t.stderr, "Listening on %s for the provider's requests\n", l.Addr())
	}
	if err := waitFor(in.wait, func() bool { return a.Ready() == nil }); err != nil {
		return nil, nil, closer, errors.New("the connection did not become ready")
	}
	return a, &personOperator{t: t, p: p, conn: conn, h: h, code: in.code, wait: in.wait}, closer, nil
}

// waitFor polls until ok or the time is up.
func waitFor(d time.Duration, ok func() bool) error {
	for end := time.Now().Add(d); !ok(); time.Sleep(20 * time.Millisecond) {
		if time.Now().After(end) {
			return fmt.Errorf("nothing happened within %s", d)
		}
	}
	return nil
}

// simOperator plays the simulator profile's person.
type simOperator struct {
	sim     *sim.Adapter
	subject adaptertest.Subject
	wait    time.Duration
	session string
	last    adapter.Reply
}

func (*simOperator) Supports(adapter.EventKind) bool { return true }

func (o *simOperator) Do(s adaptertest.Step) (adapter.Reply, error) {
	ctx, cancel := context.WithTimeout(context.Background(), o.wait)
	defer cancel()
	var err error
	switch s.Kind {
	case adapter.EventBegin:
		o.session, o.last, err = o.sim.Dial(ctx, o.subject.MSISDN, o.subject.Code)
	case adapter.EventContinue:
		o.last, err = o.sim.Send(ctx, o.session, s.Replies[len(s.Replies)-1])
	case adapter.EventEnd:
		return adapter.Reply{}, o.sim.Hang(ctx, o.session) //nolint:wrapcheck // the simulator's error
	default:
		return adapter.Reply{}, o.sim.Abort(ctx, o.session) //nolint:wrapcheck // the simulator's error
	}
	return o.last, err //nolint:wrapcheck // the simulator's error
}

// personOperator asks a person to act on the provider's simulator or phone,
// waits for what arrives and asks whether the screen showed.
type personOperator struct {
	t    tool
	p    profile.Profile
	conn cliio.Connection
	h    *adaptertest.Handler
	code string
	wait time.Duration
}

func (o *personOperator) Supports(k adapter.EventKind) bool { return tells(o.p, o.conn, k) }

func (o *personOperator) Do(s adaptertest.Step) (adapter.Reply, error) {
	say := func(w io.Writer, format string, args ...any) { _, _ = fmt.Fprintf(w, format+"\n", args...) }
	seen := len(o.h.Events())
	switch s.Kind {
	case adapter.EventBegin:
		say(o.t.stderr, "Dial %s on the test phone", o.code)
	case adapter.EventContinue:
		say(o.t.stderr, "Reply %s", s.Replies[len(s.Replies)-1])
	case adapter.EventEnd:
		say(o.t.stderr, "End the session on the phone")
	default:
		say(o.t.stderr, "Let the session time out or fail")
	}
	if err := waitFor(o.wait, func() bool { return len(o.h.Events()) > seen }); err != nil {
		return adapter.Reply{}, err
	}
	if s.Kind == adapter.EventEnd || s.Kind == adapter.EventAbort {
		return adapter.Reply{}, nil
	}
	got := o.h.Events()[seen]
	reply := adapter.Reply{Text: "got " + got.Text, End: got.Text == "bye"}
	// What arrived may differ from what was asked; the case judges it.
	say(o.t.stderr, "Does the phone show %q? [y/N]", reply.Text)
	answer, err := cliio.ReadLine(o.t.stdin)
	if err != nil || !strings.EqualFold(strings.TrimSpace(answer), "y") {
		return adapter.Reply{Text: "(the screen did not show)"}, nil //nolint:nilerr // no answer is a no
	}
	return reply, nil
}
