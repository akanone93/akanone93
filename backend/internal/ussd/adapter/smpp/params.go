// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"net"
	"net/netip"
	"strconv"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// BindMode is how a connection binds.
type BindMode string

// The bind modes. A transmitter and a receiver are two connections that
// together do what a transceiver does.
const (
	BindModeTransceiver         BindMode = "transceiver"
	BindModeTransmitter         BindMode = "transmitter"
	BindModeReceiver            BindMode = "receiver"
	BindModeTransmitterReceiver BindMode = "transmitterReceiver"
)

// SessionBy is what identifies a session.
type SessionBy string

// The ways: the session number of its_session_info, or the caller's address,
// for operators that keep one session per number.
const (
	SessionByITS     SessionBy = "itsSessionInfo"
	SessionByAddress SessionBy = "sourceAddress"
)

// OpNone marks a ussd_service_op that the operator does not use.
const OpNone = -1

// Ops are the values of ussd_service_op.
type Ops struct {
	// Begin, Continue, End and Abort are what arrives. Begin may be either
	// of two values.
	Begin, BeginAlt, Continue, End, Abort int
	// The rest are what is sent.
	Request, Response, Notify, Push int
}

// DefaultOps are the values of SMPP 3.4.
func DefaultOps() Ops {
	return Ops{
		Begin: int(OpPSSRIndication), BeginAlt: int(OpPSSDIndication), Continue: int(OpUSSRConfirm),
		End: OpNone, Abort: OpNone,
		Request: int(OpUSSRRequest), Response: int(OpPSSRResponse), Notify: int(OpUSSNRequest), Push: int(OpUSSRRequest),
	}
}

// Params configures the connections to one operator.
type Params struct {
	Host string
	Port int
	// TLS is nil for plain TCP.
	TLS                  *tls.Config
	BindMode             BindMode
	SystemID, SystemType string
	// Password is secret: it appears in no error or log.
	Password    string
	Version     byte
	TON, NPI    byte
	ServiceType string
	SessionBy   SessionBy
	Ops         Ops
	// The data_coding values of the two alphabets, and whether GSM-7 septets
	// are packed into octets.
	DCSGSM, DCSUCS2 byte
	Packed          bool
	// SAR segments long messages with sar_* parameters, else with a user
	// data header.
	SAR                 bool
	Connections, Window int
	// Throughput is the messages per second the operator allows; zero does
	// not pace.
	Throughput int
	// MaxHandlers bounds the sessions answered at once; zero is the window
	// times the connections.
	MaxHandlers                   int
	EnquireInterval, ReplyTimeout time.Duration
	ReconnectMin, ReconnectMax    time.Duration
	Country                       string
	Capabilities                  adapter.Capability
	Limits                        adapter.Limits
	// Networks are the ranges the operator is reached in; a peer outside
	// them is not spoken to (USSD-011). Empty leaves that to the address.
	Networks []netip.Prefix
	// Dial reaches the operator. It is required and comes from
	// httpx.GuardedDialer for httpx.KindUSSDOperator, so that a configured
	// host cannot reach a service of the installation (SEC-163).
	Dial func(ctx context.Context, network, address string) (net.Conn, error)
}

// ParamsFromProfile reads what an administrator filled in. A configured
// value wins over the profile's smpp object, which wins over a field's
// default. No value appears in an error.
func ParamsFromProfile(p profile.Profile, values, secrets map[string]string) (Params, error) {
	s := settings{profile: p, values: values}
	if err := s.load(); err != nil {
		return Params{}, err
	}
	o := DefaultOps()
	out := Params{
		Host: s.str("host"), Port: s.num("port", 2775), BindMode: BindMode(s.str("bindMode")),
		SystemID: s.str("systemId"), SystemType: s.str("systemType"), Password: secrets["password"],
		Version: byte(s.num("interfaceVersion", 0x34)), TON: byte(s.num("addrTon", 1)), NPI: byte(s.num("addrNpi", 1)),
		ServiceType: s.str("serviceType"), SessionBy: SessionBy(s.str("sessionBy")),
		Ops: Ops{
			Begin: s.num("opBegin", o.Begin), BeginAlt: s.num("opBeginAlt", o.BeginAlt),
			Continue: s.num("opContinue", o.Continue), End: s.num("opEnd", o.End), Abort: s.num("opAbort", o.Abort),
			Request: s.num("opRequest", o.Request), Response: s.num("opResponse", o.Response),
			Notify: s.num("opNotify", o.Notify), Push: s.num("opPush", o.Push),
		},
		DCSGSM: byte(s.num("dataCodingGsm", 0)), DCSUCS2: byte(s.num("dataCodingUcs2", 8)),
		Packed: s.str("packedGsm") == "true", SAR: s.str("segmentation") == "sar",
		Connections: s.num("connections", 1), Window: s.num("window", 10), Throughput: s.num("throughput", 0),
		MaxHandlers:     s.num("maxHandlers", 0),
		EnquireInterval: s.duration("enquireInterval"), ReplyTimeout: s.duration("replyTimeout"),
		Country: p.Country,
		Limits: adapter.Limits{
			CharsGSM7: s.num("charsGsm", p.Limits.CharsGsm), CharsUCS2: s.num("charsUcs2", p.Limits.CharsUcs2),
			Response: time.Duration(s.num("responseMs", p.Limits.ResponseMs)) * time.Millisecond,
			Session:  time.Duration(s.num("sessionMs", p.Limits.SessionMs)) * time.Millisecond,
		},
	}
	for _, name := range p.Capabilities {
		switch name {
		case "push":
			out.Capabilities |= adapter.CapabilityPush
		case "sms":
			out.Capabilities |= adapter.CapabilitySMS
		case "deliveryReports":
			out.Capabilities |= adapter.CapabilityDeliveryReports
		case "ucs2":
			out.Capabilities |= adapter.CapabilityUCS2
		}
	}
	if s.str("ucs2") == "true" {
		out.Capabilities |= adapter.CapabilityUCS2
	}
	if s.str("tls") == "true" {
		out.TLS = &tls.Config{MinVersion: tls.VersionTLS12, ServerName: s.str("tlsServerName")}
		if pem := s.str("tlsCa"); pem != "" {
			out.TLS.RootCAs = x509.NewCertPool()
			if !out.TLS.RootCAs.AppendCertsFromPEM([]byte(pem)) {
				s.bad("tlsCa")
			}
		}
	}
	return out, s.err
}

// check refuses settings no connection could work with.
func (p Params) check() error {
	var wrong string
	switch {
	case p.Dial == nil:
		wrong = "dial"
	case p.Host == "":
		wrong = "host"
	case p.Port < 1 || p.Port > 65535:
		wrong = "port"
	case p.SystemID == "" || len(p.SystemID) > 15:
		wrong = "systemId"
	case len(p.Password) > 8:
		wrong = "password"
	case len(p.SystemType) > 12:
		wrong = "systemType"
	case len(p.ServiceType) > 5:
		wrong = "serviceType"
	case p.BindMode != BindModeTransceiver && p.BindMode != BindModeTransmitter &&
		p.BindMode != BindModeReceiver && p.BindMode != BindModeTransmitterReceiver:
		wrong = "bindMode"
	case p.SessionBy != SessionByITS && p.SessionBy != SessionByAddress:
		wrong = "sessionBy"
	default:
		return nil
	}
	return plxerr.New(plxerr.InvalidFormat, "the SMPP setting %s is not usable", wrong)
}

func (p Params) address() string { return net.JoinHostPort(p.Host, strconv.Itoa(p.Port)) }
