// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"context"
	"crypto/tls"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

var (
	errClosed  = errors.New("smpp: the connection is closed")
	errTimeout = errors.New("smpp: no response in time")
)

// link is one bound connection. One goroutine reads it and one writes it.
type link struct {
	conn    net.Conn
	mode    BindMode
	timeout time.Duration
	out     chan []byte
	window  chan struct{}
	done    chan struct{}
	once    sync.Once
	wg      sync.WaitGroup
	seq     atomic.Uint32

	mu      sync.Mutex
	pending map[uint32]chan *PDU
}

// dial connects and binds. The link is serving when it returns.
func dial(ctx context.Context, p Params, mode BindMode, onMessage func(*link, *PDU)) (*link, error) {
	ctx, cancel := context.WithTimeout(ctx, p.ReplyTimeout)
	defer cancel()
	conn, err := p.Dial(ctx, "tcp", p.address())
	if err != nil {
		return nil, fmt.Errorf("smpp: dial: %w", err)
	}
	if !allowed(p.Networks, conn.RemoteAddr()) {
		_ = conn.Close()
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the operator's address is not in the allowed networks")
	}
	if p.TLS != nil {
		cfg := p.TLS.Clone()
		if cfg.ServerName == "" {
			cfg.ServerName = p.Host
		}
		secure := tls.Client(conn, cfg)
		if err := secure.HandshakeContext(ctx); err != nil {
			_ = conn.Close()
			return nil, fmt.Errorf("smpp: TLS: %w", err)
		}
		conn = secure
	}
	l := &link{
		conn: conn, mode: mode, timeout: p.ReplyTimeout,
		out: make(chan []byte, p.Window), window: make(chan struct{}, p.Window),
		done: make(chan struct{}), pending: map[uint32]chan *PDU{},
	}
	idle := p.EnquireInterval + 2*p.ReplyTimeout
	l.wg.Add(3)
	go l.write()
	go l.read(idle, onMessage)
	go l.keepAlive(p.EnquireInterval) //nolint:gosec,contextcheck // G118: it ends with the link

	id := BindTransceiver
	switch mode {
	case BindModeTransmitter:
		id = BindTransmitter
	case BindModeReceiver:
		id = BindReceiver
	}
	resp, err := l.exchange(ctx, &PDU{
		ID: id, SystemID: p.SystemID, Password: p.Password, SystemType: p.SystemType,
		InterfaceVersion: p.Version, Range: Address{TON: p.TON, NPI: p.NPI},
	})
	if err == nil && resp.Status != StatusOK {
		err = fmt.Errorf("smpp: bind refused with status %#x", uint32(resp.Status))
	}
	if err != nil {
		l.close()
		l.wg.Wait()
		return nil, err
	}
	return l, nil
}

func allowed(networks []netip.Prefix, addr net.Addr) bool {
	if len(networks) == 0 {
		return true
	}
	peer, err := netip.ParseAddrPort(addr.String())
	return err == nil && slices.ContainsFunc(networks, func(n netip.Prefix) bool { return n.Contains(peer.Addr().Unmap()) })
}

func (l *link) close() {
	l.once.Do(func() {
		close(l.done)
		_ = l.conn.Close()
	})
}

// send queues a PDU for the writer.
func (l *link) send(p *PDU) error {
	b, err := p.Marshal()
	if err != nil {
		return err
	}
	select {
	case <-l.done:
		return errClosed
	default:
	}
	select {
	case l.out <- b:
		return nil
	case <-l.done:
		return errClosed
	}
}

func (l *link) write() {
	defer l.wg.Done()
	for {
		select {
		case <-l.done:
			return
		case b := <-l.out:
			_ = l.conn.SetWriteDeadline(time.Now().Add(l.timeout))
			if _, err := l.conn.Write(b); err != nil {
				l.close()
				return
			}
		}
	}
}

// read handles what arrives until the connection fails or stays silent for
// longer than the enquiries allow.
func (l *link) read(idle time.Duration, onMessage func(*link, *PDU)) {
	defer l.wg.Done()
	defer l.close()
	buf := make([]byte, MaxPDU)
	for {
		_ = l.conn.SetReadDeadline(time.Now().Add(idle))
		if _, err := io.ReadFull(l.conn, buf[:4]); err != nil {
			return
		}
		n := binary.BigEndian.Uint32(buf)
		if n < headerLen || n > MaxPDU {
			// The stream cannot be followed past a wrong length.
			return
		}
		if _, err := io.ReadFull(l.conn, buf[4:n]); err != nil {
			return
		}
		p, err := Decode(buf[:n])
		switch {
		case errors.Is(err, ErrCommand):
			_ = l.send(&PDU{ID: GenericNack, Status: StatusBadCmd, Sequence: p.Sequence})
		case err != nil && p.ID.Response():
			l.resolve(&PDU{ID: p.ID, Status: StatusSysErr, Sequence: p.Sequence})
		case err != nil:
			_ = l.send(&PDU{ID: GenericNack, Status: StatusSysErr, Sequence: p.Sequence})
		case p.ID.Response():
			l.resolve(p)
		case p.ID == EnquireLink:
			_ = l.send(&PDU{ID: EnquireLinkResp, Sequence: p.Sequence})
		case p.ID == Unbind:
			_ = l.send(&PDU{ID: UnbindResp, Sequence: p.Sequence})
			l.flush()
			return
		case p.ID == DeliverSM || p.ID == DataSM:
			onMessage(l, p)
		default:
			_ = l.send(&PDU{ID: GenericNack, Status: StatusBadCmd, Sequence: p.Sequence})
		}
	}
}

// flush gives the writer a moment to send what is queued before closing.
func (l *link) flush() {
	for range 100 {
		if len(l.out) == 0 {
			break
		}
		time.Sleep(time.Millisecond)
	}
	time.Sleep(time.Millisecond)
}

func (l *link) resolve(p *PDU) {
	l.mu.Lock()
	ch := l.pending[p.Sequence]
	delete(l.pending, p.Sequence)
	l.mu.Unlock()
	if ch != nil {
		ch <- p
	}
}

// exchange sends a request and waits for its response, outside the window.
func (l *link) exchange(ctx context.Context, p *PDU) (*PDU, error) {
	p.Sequence = l.seq.Add(1) & 0x7FFFFFFF
	ch := make(chan *PDU, 1)
	l.mu.Lock()
	l.pending[p.Sequence] = ch
	l.mu.Unlock()
	defer func() {
		l.mu.Lock()
		delete(l.pending, p.Sequence)
		l.mu.Unlock()
	}()
	if err := l.send(p); err != nil {
		return nil, err
	}
	timer := time.NewTimer(l.timeout)
	defer timer.Stop()
	select {
	case r := <-ch:
		return r, nil
	case <-l.done:
		return nil, errClosed
	case <-ctx.Done():
		return nil, ctx.Err() //nolint:wrapcheck // the end of the context
	case <-timer.C:
		return nil, errTimeout
	}
}

// request is exchange within the window of outstanding requests.
func (l *link) request(ctx context.Context, p *PDU) (*PDU, error) {
	select {
	case l.window <- struct{}{}:
	case <-l.done:
		return nil, errClosed
	case <-ctx.Done():
		return nil, fmt.Errorf("smpp: the window is full: %w", ctx.Err())
	}
	defer func() { <-l.window }()
	return l.exchange(ctx, p)
}

// keepAlive asks the operator whether the link lives and drops it when not.
func (l *link) keepAlive(every time.Duration) {
	defer l.wg.Done()
	ticker := time.NewTicker(every)
	defer ticker.Stop()
	for {
		select {
		case <-l.done:
			return
		case <-ticker.C:
			if _, err := l.exchange(context.Background(), &PDU{ID: EnquireLink}); err != nil {
				l.close()
				return
			}
		}
	}
}

// unbind says goodbye and closes.
func (l *link) unbind() {
	_, _ = l.exchange(context.Background(), &PDU{ID: Unbind})
	l.close()
}
