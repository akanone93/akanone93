// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package smpptest plays the operator's side of SMPP over a real TCP
// listener, so that the adapter is tested as it runs (ADR-0129).
package smpptest

import (
	"crypto/tls"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"slices"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
)

const wait = 5 * time.Second

// Server is an operator. Its knobs are read under its lock, so they may be
// turned while it serves.
type Server struct {
	// Submits receives every submit_sm in order of arrival.
	Submits chan *smpp.PDU
	// Responses receives the answers to what the server sent, and Unbinds
	// counts goodbyes.
	Responses chan *smpp.PDU

	listener net.Listener
	systemID string
	password string
	wg       sync.WaitGroup

	mu       sync.Mutex
	conns    []*conn
	binds    int
	attempts int
	unbinds  int
	seq      uint32
	status   func(*smpp.PDU) smpp.Status
	hold     bool
	held     []func()
	mute     bool
	closed   bool
}

type conn struct {
	net.Conn
	mu    sync.Mutex
	bound smpp.CommandID
}

func (c *conn) write(b []byte) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	_ = c.SetWriteDeadline(time.Now().Add(wait))
	_, err := c.Write(b)
	return err //nolint:wrapcheck // a test helper
}

func (c *conn) send(p *smpp.PDU) error {
	b, err := p.Marshal()
	if err != nil {
		return err //nolint:wrapcheck // a test helper
	}
	return c.write(b)
}

// Start listens on a local port and accepts the given credentials. A non-nil
// TLS configuration makes it serve TLS.
func Start(systemID, password string, secure *tls.Config) (*Server, error) {
	l, err := net.Listen("tcp", "127.0.0.1:0") //nolint:noctx // a test server on loopback
	if err != nil {
		return nil, fmt.Errorf("smpptest: %w", err)
	}
	if secure != nil {
		l = tls.NewListener(l, secure)
	}
	s := &Server{
		Submits: make(chan *smpp.PDU, 1024), Responses: make(chan *smpp.PDU, 1024),
		listener: l, systemID: systemID, password: password,
	}
	s.wg.Add(1)
	go s.accept()
	return s, nil
}

// Port is where the server listens.
func (s *Server) Port() int { return s.listener.Addr().(*net.TCPAddr).Port }

// Close stops the server and drops its connections.
func (s *Server) Close() {
	s.mu.Lock()
	s.closed = true
	s.mu.Unlock()
	_ = s.listener.Close()
	s.Drop()
	s.wg.Wait()
}

// Drop closes every connection, as a failing network does.
func (s *Server) Drop() {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, c := range s.conns {
		_ = c.Close()
	}
	s.conns = nil
}

// SubmitStatus decides the status of each submit_sm; nil accepts all.
func (s *Server) SubmitStatus(f func(*smpp.PDU) smpp.Status) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.status = f
}

// Hold keeps the responses to submit_sm back until Release.
func (s *Server) Hold() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.hold = true
}

// Release sends the responses that were held.
func (s *Server) Release() {
	s.mu.Lock()
	held := s.held
	s.hold, s.held = false, nil
	s.mu.Unlock()
	for _, f := range held {
		f()
	}
}

// Mute stops answering enquire_link.
func (s *Server) Mute() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.mute = true
}

// Counts are the bind requests, the accepted binds and the unbinds so far.
func (s *Server) Counts() (attempts, binds, unbinds int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.attempts, s.binds, s.unbinds
}

// receiver waits for a connection that takes messages from the operator.
func (s *Server) receiver() (*conn, error) {
	for end := time.Now().Add(wait); time.Now().Before(end); time.Sleep(2 * time.Millisecond) {
		s.mu.Lock()
		for _, c := range slices.Backward(s.conns) {
			if c.bound == smpp.BindTransceiver || c.bound == smpp.BindReceiver {
				s.mu.Unlock()
				return c, nil
			}
		}
		s.mu.Unlock()
	}
	return nil, errors.New("smpptest: nothing is bound")
}

// Send sends a request to the bound client and gives it a sequence number,
// which it returns. The response arrives on Responses.
func (s *Server) Send(p *smpp.PDU) (uint32, error) {
	c, err := s.receiver()
	if err != nil {
		return 0, err
	}
	s.mu.Lock()
	s.seq++
	p.Sequence = s.seq
	s.mu.Unlock()
	return p.Sequence, c.send(p)
}

// SendRaw writes bytes as they are.
func (s *Server) SendRaw(b []byte) error {
	c, err := s.receiver()
	if err != nil {
		return err
	}
	return c.write(b)
}

func (s *Server) accept() {
	defer s.wg.Done()
	for {
		n, err := s.listener.Accept()
		if err != nil {
			return
		}
		c := &conn{Conn: n}
		s.mu.Lock()
		if s.closed {
			s.mu.Unlock()
			_ = n.Close()
			return
		}
		s.conns = append(s.conns, c)
		s.mu.Unlock()
		s.wg.Add(1)
		go s.serve(c)
	}
}

func (s *Server) serve(c *conn) {
	defer s.wg.Done()
	defer func() {
		_ = c.Close()
		s.mu.Lock()
		defer s.mu.Unlock()
		s.conns = slices.DeleteFunc(s.conns, func(o *conn) bool { return o == c })
	}()
	buf := make([]byte, smpp.MaxPDU)
	for {
		if _, err := io.ReadFull(c, buf[:4]); err != nil {
			return
		}
		n := binary.BigEndian.Uint32(buf)
		if n < 16 || n > smpp.MaxPDU {
			return
		}
		if _, err := io.ReadFull(c, buf[4:n]); err != nil {
			return
		}
		p, err := smpp.Decode(buf[:n])
		if err != nil {
			return
		}
		if !s.handle(c, p) {
			return
		}
	}
}

func (s *Server) handle(c *conn, p *smpp.PDU) bool {
	reply := &smpp.PDU{ID: p.ID | smpp.GenericNack, Sequence: p.Sequence}
	switch p.ID {
	case smpp.BindTransceiver, smpp.BindTransmitter, smpp.BindReceiver:
		s.mu.Lock()
		s.attempts++
		ok := p.SystemID == s.systemID && p.Password == s.password
		if ok {
			s.binds++
			reply.SystemID = "operator"
		} else {
			reply.Status = smpp.StatusBadPasswd
		}
		s.mu.Unlock()
		if c.send(reply) != nil || !ok {
			return false
		}
		s.mu.Lock()
		c.bound = p.ID
		s.mu.Unlock()
	case smpp.SubmitSM:
		s.mu.Lock()
		if s.status != nil {
			reply.Status = s.status(p)
		}
		s.seq++
		if reply.Status == smpp.StatusOK {
			reply.MessageID = fmt.Sprintf("m%d", s.seq)
		}
		hold := s.hold
		if hold {
			s.held = append(s.held, func() { _ = c.send(reply) })
		}
		s.mu.Unlock()
		s.Submits <- p
		if !hold {
			_ = c.send(reply)
		}
	case smpp.EnquireLink:
		s.mu.Lock()
		mute := s.mute
		s.mu.Unlock()
		if !mute {
			_ = c.send(reply)
		}
	case smpp.Unbind:
		s.mu.Lock()
		s.unbinds++
		s.mu.Unlock()
		_ = c.send(reply)
		return false
	default:
		s.Responses <- p
	}
	return true
}
