// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"bytes"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"net"
	"reflect"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

// golden pairs each PDU with its bytes: length, command, status, sequence,
// then the body.
func golden() map[string]struct {
	pdu PDU
	hex string
} {
	source, dest := Address{1, 1, "25191"}, Address{0, 0, "847"}
	message := PDU{
		ServiceType: "USSD", Source: source, Dest: dest, ESMClass: 0, DataCoding: 8, ShortMessage: []byte("hi"),
		TLVs: []TLV{{TagUSSDServiceOp, []byte{2}}},
	}
	of := func(id CommandID, seq uint32, p PDU) PDU {
		p.ID, p.Sequence = id, seq
		return p
	}
	const sm = "5553534400" + "0101323531393100" + "000038343700" + "000000" + "00" + "00" + "0000" + "0800" + "026869" + "0501000102"
	bind := PDU{SystemID: "id", Password: "pw", SystemType: "t", InterfaceVersion: 0x34, Range: Address{1, 1, ""}}
	const bound = "696400" + "707700" + "7400" + "34" + "010100"
	resp := PDU{SystemID: "smsc", TLVs: []TLV{{0x0210, []byte{0x34}}}}
	const respBody = "736d736300" + "0210000134"
	data := PDU{Source: source, Dest: dest, DataCoding: 8, TLVs: []TLV{{TagMessagePayload, []byte("hi")}}}
	const dataBody = "00" + "0101323531393100" + "000038343700" + "000008" + "042400026869"
	return map[string]struct {
		pdu PDU
		hex string
	}{
		"bind_receiver":         {of(BindReceiver, 1, bind), "0000001c" + "00000001" + "00000000" + "00000001" + bound},
		"bind_transmitter":      {of(BindTransmitter, 1, bind), "0000001c" + "00000002" + "00000000" + "00000001" + bound},
		"bind_transceiver":      {of(BindTransceiver, 1, bind), "0000001c" + "00000009" + "00000000" + "00000001" + bound},
		"bind_receiver_resp":    {of(BindReceiverResp, 1, resp), "0000001a" + "80000001" + "00000000" + "00000001" + respBody},
		"bind_transmitter_resp": {of(BindTransmitterResp, 1, resp), "0000001a" + "80000002" + "00000000" + "00000001" + respBody},
		"bind_transceiver_resp": {of(BindTransceiverResp, 1, resp), "0000001a" + "80000009" + "00000000" + "00000001" + respBody},
		"refused bind":          {PDU{ID: BindTransceiverResp, Status: StatusBadPasswd, Sequence: 1}, "00000010" + "80000009" + "0000000e" + "00000001"},
		"submit_sm":             {of(SubmitSM, 2, message), "00000034" + "00000004" + "00000000" + "00000002" + sm},
		"deliver_sm":            {of(DeliverSM, 2, message), "00000034" + "00000005" + "00000000" + "00000002" + sm},
		"submit_sm_resp":        {PDU{ID: SubmitSMResp, Sequence: 2, MessageID: "a1"}, "00000013" + "80000004" + "00000000" + "00000002" + "613100"},
		"deliver_sm_resp":       {PDU{ID: DeliverSMResp, Sequence: 2}, "00000011" + "80000005" + "00000000" + "00000002" + "00"},
		"data_sm":               {of(DataSM, 3, data), "00000028" + "00000103" + "00000000" + "00000003" + dataBody},
		"data_sm_resp":          {PDU{ID: DataSMResp, Sequence: 3, MessageID: "b"}, "00000012" + "80000103" + "00000000" + "00000003" + "6200"},
		"enquire_link":          {PDU{ID: EnquireLink, Sequence: 4}, "00000010" + "00000015" + "00000000" + "00000004"},
		"enquire_link_resp":     {PDU{ID: EnquireLinkResp, Sequence: 4}, "00000010" + "80000015" + "00000000" + "00000004"},
		"unbind":                {PDU{ID: Unbind, Sequence: 5}, "00000010" + "00000006" + "00000000" + "00000005"},
		"unbind_resp":           {PDU{ID: UnbindResp, Sequence: 5}, "00000010" + "80000006" + "00000000" + "00000005"},
		"generic_nack":          {PDU{ID: GenericNack, Status: StatusBadCmd, Sequence: 6}, "00000010" + "80000000" + "00000003" + "00000006"},
	}
}

// Verifies: USSD-005.
func TestCodec_golden_USSD_005(t *testing.T) {
	t.Parallel()
	for name, c := range golden() {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			want, err := hex.DecodeString(c.hex)
			if err != nil {
				t.Fatal(err)
			}
			got, err := c.pdu.Marshal()
			if err != nil || !bytes.Equal(got, want) {
				t.Fatalf("got %x, %v", got, err)
			}
			back, err := Decode(want)
			if err != nil || !reflect.DeepEqual(*back, c.pdu) {
				t.Fatalf("got %+v, %v", back, err)
			}
		})
	}
}

// raw frames a body under a command.
func raw(id CommandID, body string) []byte {
	b := binary.BigEndian.AppendUint32(nil, uint32(headerLen+len(body))) //nolint:gosec // G115: a short test body
	b = binary.BigEndian.AppendUint32(b, uint32(id))
	b = append(b, 0, 0, 0, 0, 0, 0, 0, 9)
	return append(b, body...)
}

// Verifies: USSD-005.
func TestDecode_malformed_USSD_005(t *testing.T) {
	t.Parallel()
	sm := "\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"
	wrongLength := raw(Unbind, "")
	wrongLength[3] = 17
	cases := map[string]struct {
		in   []byte
		want error
	}{
		"empty":                {nil, ErrLength},
		"short header":         {[]byte{0, 0, 0, 16}, ErrLength},
		"length mismatch":      {wrongLength, ErrLength},
		"too long":             {raw(SubmitSM, strings.Repeat("a", MaxPDU)), ErrLength},
		"unknown command":      {raw(0x99, ""), ErrCommand},
		"unknown response":     {raw(0x80000099, ""), ErrCommand},
		"unterminated":         {raw(BindReceiver, "abc"), ErrString},
		"string too long":      {raw(BindReceiver, strings.Repeat("a", 20)+"\x00"), ErrString},
		"body missing":         {raw(SubmitSM, ""), ErrString},
		"message cut":          {raw(SubmitSM, sm[:16]+"\x05ab"), ErrTruncated},
		"parameter header cut": {raw(SubmitSM, sm+"\x05\x01\x00"), ErrTruncated},
		"parameter value cut":  {raw(SubmitSM, sm+"\x05\x01\xff\xff\x01"), ErrTruncated},
		"trailing":             {raw(Unbind, "x"), ErrTrailing},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			p, err := Decode(c.in)
			if !errors.Is(err, c.want) {
				t.Fatalf("got %v", err)
			}
			if !errors.Is(err, ErrLength) && p.Sequence != 9 {
				t.Error("the header is lost")
			}
		})
	}
}

func TestMarshal_refuses(t *testing.T) {
	t.Parallel()
	for name, p := range map[string]PDU{
		"long password":   {ID: BindReceiver, Password: "123456789"},
		"NUL":             {ID: SubmitSM, ServiceType: "a\x00"},
		"long message":    {ID: SubmitSM, ShortMessage: make([]byte, 255)},
		"huge parameter":  {ID: DataSM, TLVs: []TLV{{1, make([]byte, MaxPDU+1)}}},
		"too long in all": {ID: DataSM, TLVs: []TLV{{1, make([]byte, MaxPDU-8)}}},
		"unknown command": {ID: 0x99},
	} {
		if _, err := p.Marshal(); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
}

// Verifies: USSD-005.
func FuzzDecode(f *testing.F) {
	for _, c := range golden() {
		b, _ := hex.DecodeString(c.hex)
		f.Add(b)
	}
	f.Fuzz(func(t *testing.T, in []byte) {
		if len(in) >= 4 && len(in) <= MaxPDU {
			// Let the fuzzer spend its time behind the length check.
			in = bytes.Clone(in)
			binary.BigEndian.PutUint32(in, uint32(len(in))) //nolint:gosec // G115: a short test body
		}
		p, err := Decode(in)
		if err != nil {
			return
		}
		out, err := p.Marshal()
		if err != nil {
			return
		}
		again, err := Decode(out)
		if err != nil {
			t.Fatalf("what was written is not read: %v", err)
		}
		if again.ID != p.ID || again.Sequence != p.Sequence || !bytes.Equal(again.ShortMessage, p.ShortMessage) {
			t.Fatal("the round trip changed the PDU")
		}
	})
}

func TestGSM7(t *testing.T) {
	t.Parallel()
	for _, text := range []string{"", "@", "Balance: 5€ [ok] {~|^\\}\f", "1234567", "12345678", "123456\r", "ÄÖÑÜ§¿äöñüà Δ"} {
		septets, ok := gsm7.Encode(text)
		if !ok || gsm7.Decode(septets) != text {
			t.Errorf("%q does not survive", text)
		}
		if got := gsm7.Decode(unpack(pack(septets, 0))); strings.TrimSuffix(got, "\r") != strings.TrimSuffix(text, "\r") {
			t.Errorf("%q packed came back as %q", text, got)
		}
	}
	if _, ok := gsm7.Encode("ሰላም"); ok {
		t.Error("Ethiopic was taken as GSM-7")
	}
	// "hello" packed, as GSM 03.38 gives it.
	if got := hex.EncodeToString(pack([]byte("hello"), 0)); got != "e8329bfd06" {
		t.Errorf("got %s", got)
	}
}

func TestParamsFromProfile(t *testing.T) {
	t.Parallel()
	p, err := profile.Lookup("ethio-telecom-smpp")
	if err != nil {
		t.Fatal(err)
	}
	got, err := ParamsFromProfile(p, map[string]string{
		"host": "h", "port": "1", "tls": "true", "ucs2": "true", "packedGsm": "true", "segmentation": "sar",
		"opRequest": "18", "responseMs": "1500",
	}, map[string]string{"password": "pw"})
	if err != nil || got.TLS == nil || !got.Packed || !got.SAR || got.Ops.Request != 18 || got.Ops.Response != 17 ||
		got.Ops.Abort != OpNone || got.Version != 0x34 || got.Window != 10 || got.EnquireInterval.Seconds() != 30 ||
		got.Limits.Response.Milliseconds() != 1500 || got.Password != "pw" {
		t.Fatalf("%v", err)
	}
	for name, value := range map[string]string{"port": "x", "enquireInterval": "-1s", "tlsCa": "nonsense", "addrTon": "300", "opBegin": "256"} {
		if _, err := ParamsFromProfile(p, map[string]string{"tls": "true", name: value}, nil); err == nil {
			t.Errorf("%s was accepted", name)
		}
	}
	p.SMPP = []byte("[]")
	if _, err := ParamsFromProfile(p, nil, nil); err == nil {
		t.Error("an unreadable profile was accepted")
	}
}

func TestParams_check(t *testing.T) {
	t.Parallel()
	good := Params{Dial: (&net.Dialer{}).DialContext, Host: "h", Port: 1, SystemID: "s", BindMode: BindModeTransceiver, SessionBy: SessionByITS}
	if err := good.check(); err != nil {
		t.Fatal(err)
	}
	for name, edit := range map[string]func(*Params){
		"dial": func(p *Params) { p.Dial = nil },
		"host": func(p *Params) { p.Host = "" }, "port": func(p *Params) { p.Port = 0 },
		"system ID": func(p *Params) { p.SystemID = "" }, "password": func(p *Params) { p.Password = "123456789" },
		"system type": func(p *Params) { p.SystemType = strings.Repeat("a", 13) },
		"service":     func(p *Params) { p.ServiceType = "123456" },
		"mode":        func(p *Params) { p.BindMode = "x" }, "session": func(p *Params) { p.SessionBy = "x" },
	} {
		p := good
		edit(&p)
		if err := p.check(); err == nil || strings.Contains(err.Error(), "123456789") {
			t.Errorf("%s: %v", name, err)
		}
	}
}
