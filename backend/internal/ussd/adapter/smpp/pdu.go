// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
)

// The bounds of one PDU. A PDU holds a header and at most a long message, so
// a larger length is a broken or hostile peer.
const (
	headerLen = 16
	// MaxPDU is the longest PDU that is read or written.
	MaxPDU = 8192
)

// CommandID names the operation of a PDU.
type CommandID uint32

// The commands of SMPP 3.4 that USSD needs; 5.0 uses the same numbers.
const (
	GenericNack         CommandID = 0x80000000
	BindReceiver        CommandID = 0x00000001
	BindTransmitter     CommandID = 0x00000002
	SubmitSM            CommandID = 0x00000004
	DeliverSM           CommandID = 0x00000005
	Unbind              CommandID = 0x00000006
	BindTransceiver     CommandID = 0x00000009
	EnquireLink         CommandID = 0x00000015
	DataSM              CommandID = 0x00000103
	responseBit         CommandID = 0x80000000
	BindReceiverResp              = BindReceiver | responseBit
	BindTransmitterResp           = BindTransmitter | responseBit
	SubmitSMResp                  = SubmitSM | responseBit
	DeliverSMResp                 = DeliverSM | responseBit
	UnbindResp                    = Unbind | responseBit
	BindTransceiverResp           = BindTransceiver | responseBit
	EnquireLinkResp               = EnquireLink | responseBit
	DataSMResp                    = DataSM | responseBit
)

// Response reports whether the command answers a request.
func (c CommandID) Response() bool { return c&responseBit != 0 }

// Status is the result a response carries.
type Status uint32

// The statuses that are acted on.
const (
	StatusOK        Status = 0x00
	StatusBadCmd    Status = 0x03
	StatusSysErr    Status = 0x08
	StatusBindFail  Status = 0x0D
	StatusBadPasswd Status = 0x0E
	StatusBadSysID  Status = 0x0F
	StatusQueueFull Status = 0x14
	StatusThrottled Status = 0x58
)

// Tag names an optional parameter.
type Tag uint16

// The optional parameters that are read or written.
const (
	TagReceiptedMessageID Tag = 0x001E
	TagSarMsgRefNum       Tag = 0x020C
	TagSarTotalSegments   Tag = 0x020E
	TagSarSegmentSeqnum   Tag = 0x020F
	TagNetworkErrorCode   Tag = 0x0423
	TagMessagePayload     Tag = 0x0424
	TagMessageState       Tag = 0x0427
	TagUSSDServiceOp      Tag = 0x0501
	TagITSSessionInfo     Tag = 0x1383
)

// The values of ussd_service_op (SMPP 3.4, 5.3.2.45). Operators differ in
// which they use, so each is configurable.
const (
	OpPSSDIndication byte = 0
	OpPSSRIndication byte = 1
	OpUSSRRequest    byte = 2
	OpUSSNRequest    byte = 3
	OpPSSRResponse   byte = 17
	OpUSSRConfirm    byte = 18
)

// TLV is one optional parameter. A tag that is not known is kept as bytes.
type TLV struct {
	Tag   Tag
	Value []byte
}

// Address is a number with its type and numbering plan.
type Address struct {
	TON, NPI byte
	Addr     string
}

// PDU is one protocol data unit. Which fields are used follows from ID.
type PDU struct {
	ID       CommandID
	Status   Status
	Sequence uint32

	// Bind and bind response.
	SystemID, Password, SystemType string
	InterfaceVersion               byte
	Range                          Address

	// submit_sm, deliver_sm and data_sm.
	ServiceType                    string
	Source, Dest                   Address
	ESMClass, ProtocolID, Priority byte
	ScheduleTime, ValidityPeriod   string
	RegisteredDelivery             byte
	ReplaceIfPresent, DataCoding   byte
	DefaultMsgID                   byte
	ShortMessage                   []byte

	// Responses to messages.
	MessageID string

	TLVs []TLV
}

// TLV returns the value of the first parameter with the tag.
func (p *PDU) TLV(t Tag) ([]byte, bool) {
	for _, v := range p.TLVs {
		if v.Tag == t {
			return v.Value, true
		}
	}
	return nil, false
}

// The reasons a PDU is refused. None quotes the PDU: it can hold numbers,
// passwords and what a person typed.
var (
	ErrLength    = errors.New("smpp: PDU length out of bounds")
	ErrTruncated = errors.New("smpp: PDU ends inside a field")
	ErrString    = errors.New("smpp: string too long or not terminated")
	ErrCommand   = errors.New("smpp: unknown command")
	ErrTrailing  = errors.New("smpp: data after the last field")
)

// reader walks a body and remembers the first failure.
type reader struct {
	b   []byte
	err error
}

func (r *reader) take(n int) []byte {
	if r.err == nil && n > len(r.b) {
		r.err = ErrTruncated
	}
	if r.err != nil {
		return nil
	}
	v := r.b[:n]
	r.b = r.b[n:]
	return v
}

func (r *reader) byte() byte {
	if v := r.take(1); v != nil {
		return v[0]
	}
	return 0
}

// cstring reads a C-octet string of at most max bytes with its NUL.
func (r *reader) cstring(max int) string {
	if r.err != nil {
		return ""
	}
	i := bytes.IndexByte(r.b[:min(max, len(r.b))], 0)
	if i < 0 {
		r.err = ErrString
		return ""
	}
	s := string(r.b[:i])
	r.b = r.b[i+1:]
	return s
}

func (r *reader) address(max int) Address {
	return Address{TON: r.byte(), NPI: r.byte(), Addr: r.cstring(max)}
}

func (r *reader) tlvs() []TLV {
	var out []TLV
	for r.err == nil && len(r.b) > 0 {
		h := r.take(4)
		if h == nil {
			break
		}
		v := r.take(int(binary.BigEndian.Uint16(h[2:])))
		if r.err == nil {
			out = append(out, TLV{Tag: Tag(binary.BigEndian.Uint16(h)), Value: bytes.Clone(v)})
		}
	}
	return out
}

// Decode reads exactly one PDU, header included. When the header is sound but
// the body is not, the returned PDU holds the header, so that a refusal can
// name the sequence number.
func Decode(b []byte) (*PDU, error) {
	if len(b) < headerLen || len(b) > MaxPDU || int(binary.BigEndian.Uint32(b)) != len(b) {
		return nil, ErrLength
	}
	p := &PDU{
		ID:       CommandID(binary.BigEndian.Uint32(b[4:])),
		Status:   Status(binary.BigEndian.Uint32(b[8:])),
		Sequence: binary.BigEndian.Uint32(b[12:]),
	}
	r := &reader{b: b[headerLen:]}
	// A refusal may leave the body out altogether.
	if p.ID.Response() && len(r.b) == 0 && known(p.ID) {
		return p, nil
	}
	switch p.ID {
	case BindReceiver, BindTransmitter, BindTransceiver:
		p.SystemID, p.Password, p.SystemType = r.cstring(16), r.cstring(9), r.cstring(13)
		p.InterfaceVersion = r.byte()
		p.Range = r.address(41)
	case BindReceiverResp, BindTransmitterResp, BindTransceiverResp:
		p.SystemID = r.cstring(16)
		p.TLVs = r.tlvs()
	case SubmitSM, DeliverSM:
		p.ServiceType = r.cstring(6)
		p.Source, p.Dest = r.address(21), r.address(21)
		p.ESMClass, p.ProtocolID, p.Priority = r.byte(), r.byte(), r.byte()
		p.ScheduleTime, p.ValidityPeriod = r.cstring(17), r.cstring(17)
		p.RegisteredDelivery, p.ReplaceIfPresent = r.byte(), r.byte()
		p.DataCoding, p.DefaultMsgID = r.byte(), r.byte()
		p.ShortMessage = bytes.Clone(r.take(int(r.byte())))
		p.TLVs = r.tlvs()
	case DataSM:
		p.ServiceType = r.cstring(6)
		p.Source, p.Dest = r.address(65), r.address(65)
		p.ESMClass, p.RegisteredDelivery, p.DataCoding = r.byte(), r.byte(), r.byte()
		p.TLVs = r.tlvs()
	case SubmitSMResp, DeliverSMResp, DataSMResp:
		p.MessageID = r.cstring(65)
		p.TLVs = r.tlvs()
	case EnquireLink, EnquireLinkResp, Unbind, UnbindResp, GenericNack:
	default:
		return p, ErrCommand
	}
	if r.err == nil && len(r.b) > 0 {
		r.err = ErrTrailing
	}
	if r.err != nil {
		return p, r.err
	}
	return p, nil
}

func known(c CommandID) bool {
	switch c &^ responseBit {
	case 0, BindReceiver, BindTransmitter, BindTransceiver, SubmitSM, DeliverSM, DataSM, Unbind, EnquireLink:
		return true
	}
	return false
}

// writer builds a body and remembers the first failure.
type writer struct {
	b   []byte
	err error
}

func (w *writer) byte(v ...byte) { w.b = append(w.b, v...) }

func (w *writer) cstring(s string, max int) {
	if len(s) >= max || bytes.IndexByte([]byte(s), 0) >= 0 {
		w.err = ErrString
		return
	}
	w.b = append(append(w.b, s...), 0)
}

func (w *writer) address(a Address, max int) {
	w.byte(a.TON, a.NPI)
	w.cstring(a.Addr, max)
}

func (w *writer) tlvs(tlvs []TLV) {
	for _, t := range tlvs {
		if len(t.Value) > MaxPDU {
			w.err = ErrLength
			return
		}
		w.b = binary.BigEndian.AppendUint16(w.b, uint16(t.Tag))
		w.b = binary.BigEndian.AppendUint16(w.b, uint16(len(t.Value))) //nolint:gosec // G115: at most MaxPDU, checked above
		w.byte(t.Value...)
	}
}

// Marshal writes the PDU. A refusal with no content is written as a header.
func (p *PDU) Marshal() ([]byte, error) {
	w := &writer{b: make([]byte, headerLen, 64)}
	if !p.ID.Response() || p.Status == StatusOK || p.MessageID != "" || p.SystemID != "" || len(p.TLVs) > 0 {
		p.body(w)
	}
	if w.err == nil && len(w.b) > MaxPDU {
		w.err = ErrLength
	}
	if w.err != nil {
		return nil, fmt.Errorf("smpp: command %#x: %w", uint32(p.ID), w.err)
	}
	binary.BigEndian.PutUint32(w.b, uint32(len(w.b))) //nolint:gosec // G115: at most MaxPDU, checked above
	binary.BigEndian.PutUint32(w.b[4:], uint32(p.ID))
	binary.BigEndian.PutUint32(w.b[8:], uint32(p.Status))
	binary.BigEndian.PutUint32(w.b[12:], p.Sequence)
	return w.b, nil
}

func (p *PDU) body(w *writer) {
	switch p.ID {
	case BindReceiver, BindTransmitter, BindTransceiver:
		w.cstring(p.SystemID, 16)
		w.cstring(p.Password, 9)
		w.cstring(p.SystemType, 13)
		w.byte(p.InterfaceVersion)
		w.address(p.Range, 41)
	case BindReceiverResp, BindTransmitterResp, BindTransceiverResp:
		w.cstring(p.SystemID, 16)
		w.tlvs(p.TLVs)
	case SubmitSM, DeliverSM:
		w.cstring(p.ServiceType, 6)
		w.address(p.Source, 21)
		w.address(p.Dest, 21)
		w.byte(p.ESMClass, p.ProtocolID, p.Priority)
		w.cstring(p.ScheduleTime, 17)
		w.cstring(p.ValidityPeriod, 17)
		if len(p.ShortMessage) > 254 {
			w.err = ErrString
			return
		}
		w.byte(p.RegisteredDelivery, p.ReplaceIfPresent, p.DataCoding, p.DefaultMsgID, byte(len(p.ShortMessage))) //nolint:gosec // G115: at most 254, checked above
		w.byte(p.ShortMessage...)
		w.tlvs(p.TLVs)
	case DataSM:
		w.cstring(p.ServiceType, 6)
		w.address(p.Source, 65)
		w.address(p.Dest, 65)
		w.byte(p.ESMClass, p.RegisteredDelivery, p.DataCoding)
		w.tlvs(p.TLVs)
	case SubmitSMResp, DeliverSMResp, DataSMResp:
		w.cstring(p.MessageID, 65)
		w.tlvs(p.TLVs)
	case EnquireLink, EnquireLinkResp, Unbind, UnbindResp, GenericNack:
	default:
		w.err = ErrCommand
	}
}
