// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpptest_test

import (
	"encoding/binary"
	"io"
	"net"
	"strconv"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp/smpptest"
)

const (
	system = "plux"
	secret = "hunter2"
)

func start(t *testing.T) *smpptest.Server {
	t.Helper()
	s, err := smpptest.Start(system, secret, nil)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(s.Close)
	return s
}

func dial(t *testing.T, s *smpptest.Server) net.Conn {
	t.Helper()
	c, err := (&net.Dialer{}).DialContext(t.Context(), "tcp", net.JoinHostPort("127.0.0.1", strconv.Itoa(s.Port())))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = c.Close() })
	if err := c.SetDeadline(time.Now().Add(10 * time.Second)); err != nil {
		t.Fatal(err)
	}
	return c
}

func write(t *testing.T, c net.Conn, p *smpp.PDU) {
	t.Helper()
	b, err := p.Marshal()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := c.Write(b); err != nil {
		t.Fatal(err)
	}
}

// read returns the next PDU, or nil when the server closed the connection.
func read(t *testing.T, c net.Conn) *smpp.PDU {
	t.Helper()
	head := make([]byte, 4)
	if _, err := io.ReadFull(c, head); err != nil {
		return nil
	}
	b := make([]byte, binary.BigEndian.Uint32(head))
	copy(b, head)
	if _, err := io.ReadFull(c, b[4:]); err != nil {
		t.Fatal(err)
	}
	p, err := smpp.Decode(b)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

func ask(t *testing.T, c net.Conn, p *smpp.PDU) *smpp.PDU {
	t.Helper()
	write(t, c, p)
	reply := read(t, c)
	if reply == nil || reply.Sequence != p.Sequence || reply.ID != p.ID|smpp.GenericNack {
		t.Fatalf("the reply to %v is %+v", p.ID, reply)
	}
	return reply
}

func bound(t *testing.T, s *smpptest.Server) net.Conn {
	t.Helper()
	c := dial(t, s)
	if r := ask(t, c, &smpp.PDU{ID: smpp.BindTransceiver, Sequence: 1, SystemID: system, Password: secret}); r.Status != smpp.StatusOK {
		t.Fatalf("bind: %v", r.Status)
	}
	return c
}

// Verifies: USSD-007.
// The simulated operator refuses a wrong password and ends the connection, and
// hangs up on a length no PDU has.
func TestRefuses_USSD_007(t *testing.T) {
	t.Parallel()
	s := start(t)
	c := dial(t, s)
	r := ask(t, c, &smpp.PDU{ID: smpp.BindTransceiver, Sequence: 1, SystemID: system, Password: "wrong"})
	if r.Status != smpp.StatusBadPasswd || read(t, c) != nil {
		t.Errorf("a wrong password: %v", r.Status)
	}
	if attempts, binds, _ := s.Counts(); attempts != 1 || binds != 0 {
		t.Errorf("%d attempts, %d binds", attempts, binds)
	}
	for name, length := range map[string]uint32{"too short": 4, "too long": smpp.MaxPDU + 1} {
		c := dial(t, s)
		if _, err := c.Write(binary.BigEndian.AppendUint32(nil, length)); err != nil {
			t.Fatal(err)
		}
		if read(t, c) != nil {
			t.Errorf("a PDU %s was answered", name)
		}
	}
}

// Verifies: USSD-007.
// The operator answers submits with the status it is told, holds answers
// until released, sends to the bound client, and counts goodbyes.
func TestKnobs_USSD_007(t *testing.T) {
	t.Parallel()
	s := start(t)
	c := bound(t, s)
	submit := func(seq uint32) *smpp.PDU { return &smpp.PDU{ID: smpp.SubmitSM, Sequence: seq} }
	if r := ask(t, c, submit(2)); r.Status != smpp.StatusOK || r.MessageID == "" {
		t.Errorf("a submit: %+v", r)
	}
	s.SubmitStatus(func(*smpp.PDU) smpp.Status { return smpp.StatusBadPasswd })
	if r := ask(t, c, submit(3)); r.Status != smpp.StatusBadPasswd || r.MessageID != "" {
		t.Errorf("a refused submit: %+v", r)
	}
	s.SubmitStatus(nil)

	s.Hold()
	write(t, c, submit(4))
	for range 3 {
		<-s.Submits
	}
	if r := ask(t, c, &smpp.PDU{ID: smpp.EnquireLink, Sequence: 5}); r.Status != smpp.StatusOK {
		t.Errorf("an enquiry while a submit is held: %v", r.Status)
	}
	s.Release()
	if r := read(t, c); r == nil || r.Sequence != 4 {
		t.Errorf("the released answer = %+v", r)
	}

	s.Mute()
	write(t, c, &smpp.PDU{ID: smpp.EnquireLink, Sequence: 6})
	if r := ask(t, c, submit(7)); r.Sequence != 7 {
		t.Errorf("a muted enquiry was answered: %+v", r)
	}

	seq, err := s.Send(&smpp.PDU{ID: smpp.EnquireLink})
	if err != nil {
		t.Fatal(err)
	}
	got := read(t, c)
	if got == nil || got.Sequence != seq {
		t.Fatalf("the client got %+v", got)
	}
	write(t, c, &smpp.PDU{ID: smpp.EnquireLink | smpp.GenericNack, Sequence: seq})
	if r := <-s.Responses; r.Sequence != seq {
		t.Errorf("the response = %+v", r)
	}
	if err := s.SendRaw([]byte{1, 2, 3}); err != nil {
		t.Fatal(err)
	}
	raw := make([]byte, 3)
	if _, err := io.ReadFull(c, raw); err != nil || raw[2] != 3 {
		t.Errorf("the raw bytes = %v, %v", raw, err)
	}

	ask(t, c, &smpp.PDU{ID: smpp.Unbind, Sequence: 8})
	if _, _, unbinds := s.Counts(); unbinds != 1 || read(t, c) != nil {
		t.Errorf("%d unbinds", unbinds)
	}
}

// Verifies: USSD-007.
// A dropped or closed operator ends its connections.
func TestDropAndClose_USSD_007(t *testing.T) {
	t.Parallel()
	s := start(t)
	c := bound(t, s)
	s.Drop()
	if read(t, c) != nil {
		t.Error("a dropped connection is open")
	}
	c = bound(t, s)
	s.Close()
	if read(t, c) != nil {
		t.Error("a closed operator kept a connection")
	}
}
