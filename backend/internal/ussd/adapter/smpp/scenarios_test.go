// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp_test

import (
	"context"
	"crypto/tls"
	"errors"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"runtime"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/adaptertest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp/smpptest"
)

// funcHandler answers as the test says.
type funcHandler struct {
	adaptertest.Handler
	answer func(context.Context, adapter.Event) (adapter.Reply, error)
}

func (h *funcHandler) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	_, _ = h.Handler.HandleUSSD(ctx, e)
	return h.answer(ctx, e)
}

func echo(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	return adapter.Reply{Text: "got " + e.Text}, nil
}

// Two sessions of three steps keep apart, each with its own session number.
//
// Verifies: USSD-005.
func TestSessions_USSD_005(t *testing.T) {
	t.Parallel()
	h := &adaptertest.Handler{}
	r := start(t, h, nil)
	r.ready()
	for seq, text := range []string{"*847*1#", "2", "bye"} {
		for _, session := range []byte{1, 2} {
			op := smpp.OpUSSRConfirm
			if seq == 0 {
				op = smpp.OpPSSRIndication
			}
			out := r.step(ussd(op, session, byte(seq), text))
			info := tlv(out, smpp.TagITSSessionInfo)
			end := text == "bye"
			if len(info) != 2 || info[0] != session || info[1]>>1 != byte(seq) || (info[1]&1 == 1) != end {
				t.Fatalf("session info %x", info)
			}
			if out.Dest.Addr != number || out.Source.Addr != "847" || string(out.ShortMessage) != "got "+text {
				t.Fatalf("screen %q", out.ShortMessage)
			}
		}
	}
	events := h.Events()
	if events[0].Session == events[1].Session || events[0].Session != events[4].Session ||
		events[0].SubCode != "1" || events[4].Sequence != 2 || strings.Contains(events[0].Session, number) {
		t.Error("the sessions are not told apart")
	}
}

// The end of the session bit and data_sm are understood, the code may stand in
// the destination, packed GSM-7 and UCS-2 are read, and a source address can
// identify the session.
func TestInboundForms(t *testing.T) {
	t.Parallel()
	h := &adaptertest.Handler{}
	r := start(t, h, func(p *smpp.Params) { p.SessionBy = smpp.SessionByAddress })
	r.ready()
	begin := ussd(smpp.OpPSSDIndication, 1, 0, "")
	begin.TLVs = begin.TLVs[:1]
	out := r.step(begin)
	if string(out.ShortMessage) != "got *847#" {
		t.Errorf("got %q", out.ShortMessage)
	}
	data := &smpp.PDU{
		ID: smpp.DataSM, Source: begin.Source, Dest: begin.Dest, DataCoding: 8,
		TLVs: []smpp.TLV{{Tag: smpp.TagUSSDServiceOp, Value: []byte{18}}, {Tag: smpp.TagMessagePayload, Value: []byte{0, '5'}}},
	}
	if out = r.step(data); string(out.ShortMessage) != "got 5" {
		t.Errorf("got %q", out.ShortMessage)
	}
	latin := ussd(18, 1, 0, "caf\xe9")
	latin.DataCoding = 3
	if out = r.step(latin); string(out.ShortMessage) != "got caf\x05" {
		t.Errorf("got %q", out.ShortMessage)
	}
	ended := ussd(18, 1, 0, "")
	ended.TLVs[1].Value[1] |= 1
	r.send(ended)
	eventually(t, func() bool { return len(h.Events()) == 4 })
	events := h.Events()
	if events[3].Kind != adapter.EventEnd || events[0].Session != events[3].Session {
		t.Error("the end of the session was not seen")
	}
}

// What is not understood is refused, garbage ends the connection, and the
// adapter binds again.
//
// Verifies: USSD-011.
func TestRefusalsAndGarbage_USSD_011(t *testing.T) {
	t.Parallel()
	h := &adaptertest.Handler{}
	r := start(t, h, nil)
	r.ready()
	bad := []*smpp.PDU{ussd(99, 1, 0, "x"), ussd(1, 1, 0, "*847#"), ussd(1, 1, 0, "*847#")}
	bad[1].Source.Addr = "12"
	bad[2].TLVs = bad[2].TLVs[:1]
	for _, p := range bad {
		if resp := r.send(p); resp.Status != smpp.StatusSysErr {
			t.Errorf("status %#x", resp.Status)
		}
	}
	if resp := r.send(&smpp.PDU{ID: smpp.DeliverSM, ShortMessage: []byte("hello")}); resp.Status != smpp.StatusOK {
		t.Errorf("a plain message: %#x", resp.Status)
	}
}

func TestGarbage(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, nil)
	r.ready()
	header := func(n, id byte) []byte { return []byte{0, 0, 0, n, 0, 0, 0, id, 0, 0, 0, 0, 0, 0, 0, 7} }
	// An unknown command and a body that cannot be read are nacked.
	for _, raw := range [][]byte{header(16, 0x99), append(header(17, 6), 'x'), header(16, 0x21)} {
		if err := r.server.SendRaw(raw); err != nil {
			t.Fatal(err)
		}
		if resp := receive(t, r.server.Responses); resp.ID != smpp.GenericNack || resp.Sequence != 7 {
			t.Errorf("got %#x", resp.ID)
		}
	}
	for _, raw := range [][]byte{{0xff, 0xff, 0xff, 0xff}, header(16, 6)} {
		_, before, _ := r.server.Counts()
		if err := r.server.SendRaw(raw); err != nil {
			t.Fatal(err)
		}
		eventually(t, func() bool { _, now, _ := r.server.Counts(); return now > before })
		r.ready()
	}
}

// A connection that drops is bound again and a running session goes on, over
// any connection.
//
// Verifies: USSD-005, USSD-010.
func TestReconnect_USSD_005(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, func(p *smpp.Params) { p.Connections = 2 })
	eventually(t, func() bool { _, n, _ := r.server.Counts(); return n == 2 })
	r.step(ussd(1, 1, 0, "*847#"))
	r.server.Drop()
	eventually(t, func() bool { _, n, _ := r.server.Counts(); return n == 4 })
	r.ready()
	if out := r.step(ussd(18, 1, 1, "1")); string(out.ShortMessage) != "got 1" {
		t.Errorf("got %q", out.ShortMessage)
	}
}

// A refused password is not retried in a burst.
//
// Verifies: USSD-005.
func TestWrongPassword_USSD_005(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, func(p *smpp.Params) {
		p.Password, p.ReconnectMin, p.ReconnectMax = "wrong", 50*time.Millisecond, time.Second
	})
	time.Sleep(300 * time.Millisecond)
	attempts, binds, _ := r.server.Counts()
	if attempts < 1 || attempts > 7 || binds != 0 || r.a.Ready() == nil {
		t.Errorf("%d attempts, %d binds", attempts, binds)
	}
	if strings.Contains(r.logs.String(), "wrong") {
		t.Error("the password is logged")
	}
}

// A silent operator is noticed by enquire_link.
func TestEnquireLink(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, func(p *smpp.Params) {
		p.EnquireInterval, p.ReplyTimeout = 20*time.Millisecond, 200*time.Millisecond
	})
	r.ready()
	time.Sleep(100 * time.Millisecond)
	if _, n, _ := r.server.Counts(); n != 1 {
		t.Fatalf("%d binds while answered", n)
	}
	if _, err := r.server.Send(&smpp.PDU{ID: smpp.EnquireLink}); err != nil {
		t.Fatal(err)
	}
	if resp := receive(t, r.server.Responses); resp.ID != smpp.EnquireLinkResp {
		t.Errorf("got %#x", resp.ID)
	}
	r.server.Mute()
	eventually(t, func() bool { _, n, _ := r.server.Counts(); return n > 1 })
}

// The operator may unbind.
func TestUnbindByOperator(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, nil)
	r.ready()
	if resp := r.send(&smpp.PDU{ID: smpp.Unbind}); resp.ID != smpp.UnbindResp {
		t.Errorf("got %#x", resp.ID)
	}
	eventually(t, func() bool { _, n, _ := r.server.Counts(); return n == 2 })
}

// No more requests are outstanding than the window allows.
//
// Verifies: USSD-005.
func TestWindow_USSD_005(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, func(p *smpp.Params) { p.Window = 1 })
	r.ready()
	r.server.Hold()
	sms := adapter.SMS{ID: "1", MSISDN: "+" + number, Sender: "Bank", Text: "a"}
	first := make(chan error, 1)
	go func() {
		_, err := r.a.SendSMS(context.Background(), sms)
		first <- err
	}()
	receive(t, r.server.Submits)
	ctx, cancel := context.WithTimeout(context.Background(), 100*time.Millisecond)
	defer cancel()
	if _, err := r.a.SendSMS(ctx, sms); err == nil || strings.Contains(err.Error(), number) {
		t.Errorf("a full window: %v", err)
	}
	if len(r.server.Submits) != 0 {
		t.Error("more than the window was sent")
	}
	r.server.Release()
	if err := <-first; err != nil {
		t.Error(err)
	}
}

// A throttling operator is asked again, more slowly, and not for ever.
//
// Verifies: USSD-005.
func TestThrottling_USSD_005(t *testing.T) {
	t.Parallel()
	r := start(t, &adaptertest.Handler{}, func(p *smpp.Params) { p.Throughput = 1000 })
	r.ready()
	calls := 0
	r.server.SubmitStatus(func(*smpp.PDU) smpp.Status {
		calls++
		if calls == 1 {
			return smpp.StatusThrottled
		}
		return smpp.StatusOK
	})
	sms := adapter.SMS{ID: "1", MSISDN: "+" + number, Sender: "847", Text: "a"}
	began := time.Now()
	if id, err := r.a.SendSMS(context.Background(), sms); err != nil || id == "" || time.Since(began) < 100*time.Millisecond {
		t.Errorf("%q %v after %v", id, err, time.Since(began))
	}
	r.server.SubmitStatus(func(*smpp.PDU) smpp.Status { return smpp.StatusSysErr })
	if _, err := r.a.SendSMS(context.Background(), sms); err == nil {
		t.Error("a refusal was not reported")
	}
}

// A long message is sent in segments that join, in both alphabets and both
// ways of joining them.
func TestSMSSegments(t *testing.T) {
	t.Parallel()
	gsm := strings.Repeat("a", 152) + "€" + strings.Repeat("b", 20)
	ucs := strings.Repeat("ሀ", 66) + "😀" + strings.Repeat("ለ", 10)
	cases := map[string]struct {
		edit   func(*smpp.Params)
		text   string
		enc    adapter.Encoding
		first  int
		coding byte
	}{
		"GSM with headers": {nil, gsm, adapter.EncodingGSM7, 6 + 152, 0},
		"GSM packed":       {func(p *smpp.Params) { p.Packed = true }, gsm, adapter.EncodingGSM7, 6 + 134, 0},
		"UCS-2 with sar":   {func(p *smpp.Params) { p.SAR = true }, ucs, adapter.EncodingUCS2, 132, 8},
		"GSM falls back":   {nil, ucs, adapter.EncodingGSM7, 6 + 132, 8},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := start(t, &adaptertest.Handler{}, c.edit)
			r.ready()
			id, err := r.a.SendSMS(context.Background(), adapter.SMS{ID: "x", MSISDN: "+" + number, Sender: "+2518", Text: c.text, Encoding: c.enc})
			if err != nil || id == "" {
				t.Fatal(err)
			}
			one, two := receive(t, r.server.Submits), receive(t, r.server.Submits)
			if len(one.ShortMessage) != c.first || one.DataCoding != c.coding || one.RegisteredDelivery != 0 || two.RegisteredDelivery != 1 {
				t.Errorf("first segment of %d octets, coding %d", len(one.ShortMessage), one.DataCoding)
			}
			if sar := tlv(two, smpp.TagSarSegmentSeqnum); one.ESMClass == 0 && (len(sar) != 1 || sar[0] != 2) {
				t.Error("nothing joins the segments")
			}
		})
	}
	r := start(t, &adaptertest.Handler{}, nil)
	r.ready()
	long := adapter.SMS{ID: "x", MSISDN: "+" + number, Text: strings.Repeat("a", 153*256)}
	if _, err := r.a.SendSMS(context.Background(), long); err == nil {
		t.Error("more than 255 segments were sent")
	}
}

// Receipts arrive as parameters or as text.
//
// Verifies: USSD-005.
func TestReceipts_USSD_005(t *testing.T) {
	t.Parallel()
	h := &adaptertest.Handler{}
	r := start(t, h, nil)
	r.ready()
	r.send(&smpp.PDU{ID: smpp.DeliverSM, ESMClass: 4, TLVs: []smpp.TLV{
		{Tag: smpp.TagReceiptedMessageID, Value: []byte("m1\x00")},
		{Tag: smpp.TagMessageState, Value: []byte{5}},
		{Tag: smpp.TagNetworkErrorCode, Value: []byte{3, 0, 34}},
	}})
	r.send(&smpp.PDU{ID: smpp.DeliverSM, ESMClass: 4, ShortMessage: []byte("id:m2 sub:001 dlvrd:001 stat:DELIVRD err:000 text:id:evil")})
	r.send(&smpp.PDU{ID: smpp.DeliverSM, ESMClass: 4, ShortMessage: []byte("id:m3 stat:EXPIRED err:12 Text:x")})
	got := h.Deliveries()
	want := []adapter.DeliveryReport{
		{ProviderID: "m1", State: adapter.DeliveryFailed, Reason: "3-34"},
		{ProviderID: "m2", State: adapter.DeliveryDelivered},
		{ProviderID: "m3", State: adapter.DeliveryFailed, Reason: "12"},
	}
	if len(got) != len(want) {
		t.Fatalf("%d reports", len(got))
	}
	for i, w := range want {
		g := got[i]
		if g.Adapter != "et" || g.At.IsZero() || g.ProviderID != w.ProviderID || g.State != w.State || g.Reason != w.Reason {
			t.Errorf("report %d: %+v", i, g)
		}
	}
	h.Err = errors.New("down")
	if resp := r.send(&smpp.PDU{ID: smpp.DeliverSM, ESMClass: 4, ShortMessage: []byte("id:m4 stat:DELIVRD")}); resp.Status != smpp.StatusSysErr {
		t.Errorf("an unrecorded report: %#x", resp.Status)
	}
}

func TestPush(t *testing.T) {
	t.Parallel()
	for _, by := range []smpp.SessionBy{smpp.SessionByITS, smpp.SessionByAddress} {
		t.Run(string(by), func(t *testing.T) {
			t.Parallel()
			h := &adaptertest.Handler{}
			r := start(t, h, func(p *smpp.Params) { p.SessionBy = by })
			r.ready()
			push := adapter.Push{MSISDN: "+" + number, ShortCode: "847", Text: "ሰላም", Encoding: adapter.EncodingUCS2, Reply: true}
			session, err := r.a.Push(context.Background(), push)
			if err != nil {
				t.Fatal(err)
			}
			out := receive(t, r.server.Submits)
			if tlv(out, smpp.TagUSSDServiceOp)[0] != smpp.OpUSSRRequest || out.DataCoding != 8 {
				t.Error("the push is not a request")
			}
			// The reply belongs to the pushed session.
			reply := ussd(18, 0, 0, "1")
			if info := tlv(out, smpp.TagITSSessionInfo); info != nil {
				reply.TLVs[1].Value[0] = info[0]
			}
			r.step(reply)
			if h.Events()[0].Session != session {
				t.Error("another session")
			}
			push.Reply = false
			push.Text = strings.Repeat("a", 300)
			push.Encoding = adapter.EncodingGSM7
			if _, err := r.a.Push(context.Background(), push); err != nil {
				t.Fatal(err)
			}
			out = receive(t, r.server.Submits)
			if tlv(out, smpp.TagUSSDServiceOp)[0] != smpp.OpUSSNRequest || len(tlv(out, smpp.TagMessagePayload)) != 300 {
				t.Error("the notice is wrong")
			}
		})
	}
}

// Above the bound a new session is told that the service is busy without the
// handler, a running one is throttled beyond twice the bound, and a failing,
// slow or panicking handler ends the session.
func TestOverloadAndFailures(t *testing.T) {
	t.Parallel()
	release := make(chan struct{})
	h := &funcHandler{}
	h.answer = func(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
		switch e.Text {
		case "err":
			return adapter.Reply{}, errors.New("no")
		case "panic":
			panic("boom")
		case "slow":
			<-release
		}
		return echo(ctx, e)
	}
	r := start(t, h, func(p *smpp.Params) { p.MaxHandlers = 1; p.Limits.Response = time.Second })
	defer close(release)
	r.ready()
	for _, text := range []string{"err", "panic"} {
		if out := r.step(ussd(18, 1, 1, text)); !strings.HasPrefix(string(out.ShortMessage), "Service unavailable") {
			t.Errorf("got %q", out.ShortMessage)
		}
	}
	// A place is free again once the operator's answer has been read.
	settle := func() { time.Sleep(100 * time.Millisecond) }
	settle()
	r.send(ussd(18, 1, 2, "slow"))
	if out := r.step(ussd(1, 2, 0, "*847#")); !strings.HasPrefix(string(out.ShortMessage), "The service is busy") {
		t.Errorf("got %q", out.ShortMessage)
	}
	settle()
	r.send(ussd(18, 3, 1, "slow"))
	if resp := r.send(ussd(18, 4, 1, "1")); resp.Status != smpp.StatusThrottled {
		t.Errorf("status %#x", resp.Status)
	}
	// The budget ends the two slow sessions.
	for range 2 {
		if out := receive(t, r.server.Submits); !strings.HasPrefix(string(out.ShortMessage), "Service unavailable") {
			t.Errorf("got %q", out.ShortMessage)
		}
	}
}

// Ending Run answers what is in flight, unbinds and leaves no goroutine.
//
// Verifies: USSD-005.
func TestDrain_USSD_005(t *testing.T) {
	t.Parallel()
	release := make(chan struct{})
	h := &funcHandler{}
	h.answer = func(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
		<-release
		return echo(ctx, e)
	}
	r := start(t, h, nil)
	r.ready()
	r.send(ussd(18, 1, 1, "last"))
	eventually(t, func() bool { return len(h.Events()) == 1 })
	stopped := make(chan struct{})
	go func() { r.stop(); close(stopped) }()
	time.Sleep(20 * time.Millisecond)
	close(release)
	if out := receive(t, r.server.Submits); string(out.ShortMessage) != "got last" {
		t.Errorf("got %q", out.ShortMessage)
	}
	<-stopped
	if _, _, unbinds := r.server.Counts(); unbinds != 1 || r.a.Ready() == nil {
		t.Errorf("%d unbinds", unbinds)
	}
}

// Nothing of the adapter runs after Run has returned. It is not parallel, so
// that only its own goroutines are counted.
func TestNoGoroutineLeft(t *testing.T) {
	before := runtime.NumGoroutine()
	server, err := smpptest.Start(systemID, password, nil)
	if err != nil {
		t.Fatal(err)
	}
	p := params(server.Port())
	p.Connections = 3
	a, err := smpp.New(adapter.Config{ID: "et"}, p, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error)
	go func() { done <- a.Run(ctx, &adaptertest.Handler{}) }()
	eventually(t, func() bool { _, n, _ := server.Counts(); return n == 3 })
	cancel()
	if err := <-done; err != nil {
		t.Fatal(err)
	}
	server.Close()
	eventually(t, func() bool { return runtime.NumGoroutine() <= before })
}

// A transmitter and a receiver work together, over TLS.
//
// Verifies: USSD-005.
func TestSplitBindOverTLS_USSD_005(t *testing.T) {
	t.Parallel()
	web := httptest.NewTLSServer(nil)
	t.Cleanup(web.Close)
	server, err := smpptest.Start(systemID, password, &tls.Config{MinVersion: tls.VersionTLS12, Certificates: web.TLS.Certificates})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	p := params(server.Port())
	p.BindMode = smpp.BindModeTransmitterReceiver
	p.TLS = web.Client().Transport.(*http.Transport).TLSClientConfig.Clone()
	h := &adaptertest.Handler{}
	a, err := smpp.New(adapter.Config{ID: "et"}, p, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error)
	go func() { done <- a.Run(ctx, h) }()
	defer func() {
		cancel()
		<-done
	}()
	eventually(t, func() bool { _, n, _ := server.Counts(); return n == 2 })
	// A bind counts before the adapter has read its answer.
	eventually(t, func() bool {
		_, err := a.Push(ctx, adapter.Push{MSISDN: "+" + number, ShortCode: "847", Text: "hi"})
		return err == nil
	})
	if _, err := server.Send(ussd(1, 1, 0, "*847#")); err != nil {
		t.Fatal(err)
	}
	eventually(t, func() bool { return len(h.Events()) == 1 })
}

// A setting no connection could work with is refused, and a dial that fails
// is retried.
func TestNewAndDial(t *testing.T) {
	t.Parallel()
	if _, err := smpp.New(adapter.Config{}, smpp.Params{}, limits.Defaults()); err == nil {
		t.Error("accepted")
	}
	p := params(1)
	p.Dial = nil
	if _, err := smpp.New(adapter.Config{}, p, limits.Defaults()); err == nil {
		t.Error("an adapter without a guarded dialer was accepted")
	}
	var dials atomic.Int32
	p.Dial = func(context.Context, string, string) (net.Conn, error) {
		dials.Add(1)
		return nil, errors.New("unreachable")
	}
	a, err := smpp.New(adapter.Config{ID: "et"}, p, limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	if _, err := a.Push(context.Background(), adapter.Push{MSISDN: "+" + number}); err == nil || a.Ready() == nil {
		t.Error("an unbound adapter pushed")
	}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error)
	go func() { done <- a.Run(ctx, &adaptertest.Handler{}) }()
	eventually(t, func() bool { return dials.Load() > 2 })
	cancel()
	<-done
}

// An operator outside the allowed networks is not bound to.
//
// Verifies: USSD-011.
func TestNetworks_USSD_011(t *testing.T) {
	t.Parallel()
	for network, bound := range map[string]bool{"127.0.0.0/8": true, "10.0.0.0/8": false} {
		server, err := smpptest.Start(systemID, password, nil)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(server.Close)
		cfg := adapter.Config{ID: "et", Networks: []netip.Prefix{netip.MustParsePrefix(network)}}
		a, err := smpp.New(cfg, params(server.Port()), limits.Defaults())
		if err != nil {
			t.Fatal(err)
		}
		ctx, cancel := context.WithCancel(context.Background())
		done := make(chan error)
		go func() { done <- a.Run(ctx, &adaptertest.Handler{}) }()
		time.Sleep(100 * time.Millisecond)
		if attempts, _, _ := server.Counts(); (a.Ready() == nil) != bound || (attempts > 0) != bound {
			t.Errorf("%s: %d bind attempts", network, attempts)
		}
		cancel()
		<-done
	}
}
