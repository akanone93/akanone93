// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package media

import (
	"bytes"
	"encoding/binary"
	"errors"
	"testing"
)

// box builds an MP4 box of kind with payload.
func box(kind string, payload ...[]byte) []byte {
	body := bytes.Join(payload, nil)
	out := binary.BigEndian.AppendUint32(nil, uint32(8+len(body))) //nolint:gosec // G115: a small test box
	return append(append(out, kind...), body...)
}

func ftyp(major string, compat ...string) []byte {
	p := []byte(major + "\x00\x00\x02\x00")
	for _, c := range compat {
		p = append(p, c...)
	}
	return box("ftyp", p)
}

// TestSniffVideoAndAudio_AST_005 checks that MP4 video, MP4 audio and MP3
// are typed from their bytes, and that AVIF and AAC frames are not taken
// for them.
// Verifies: AST-005, SRV-060.
func TestSniffVideoAndAudio_AST_005(t *testing.T) {
	t.Parallel()
	frame := []byte{0xff, 0xfb, 0x90, 0x64, 0, 0, 0, 0}
	for name, c := range map[string]struct {
		data []byte
		want string
	}{
		"mp4":         {append(ftyp("isom", "isom", "iso2", "avc1", "mp41"), box("mdat")...), MP4Video},
		"mp4 by mp42": {ftyp("mp42", "mp42", "isom"), MP4Video},
		"m4a":         {ftyp("M4A ", "M4A ", "mp42", "isom"), MP4Audio},
		"mp3 id3":     {append([]byte("ID3\x04\x00\x00\x00\x00\x00\x00"), frame...), MP3},
		"mp3 frame":   {frame, MP3},
	} {
		got, err := Sniff(c.data)
		if err != nil || got != c.want {
			t.Errorf("%s: got %q, %v; want %q", name, got, err, c.want)
		}
	}
	for name, data := range map[string][]byte{
		"avif": ftyp("avif", "avif", "mif1", "miaf"),
		"heic": ftyp("heic", "mif1", "heic"),
		"aac":  {0xff, 0xf1, 0x50, 0x80, 0, 0, 0, 0},
	} {
		if got, err := Sniff(data); !errors.Is(err, ErrUnsupported) {
			t.Errorf("%s: got %q, %v; want ErrUnsupported", name, got, err)
		}
	}
}

// TestStripMP4_AST_005 checks that an MP4 file loses its udta and meta
// boxes as free boxes of the same size, so the media data does not move.
// Verifies: AST-005, SRV-060.
func TestStripMP4_AST_005(t *testing.T) {
	t.Parallel()
	title := []byte("\xa9nam The clinic, filmed at 51.5N 0.1W")
	in := bytes.Join([][]byte{
		ftyp("isom", "isom"),
		box("moov", box("mvhd", make([]byte, 12)), box("udta", box("\xa9nam", title)),
			box("trak", box("tkhd", make([]byte, 8)), box("meta", []byte("handler author")))),
		box("meta", []byte("top level")),
		box("mdat", []byte("frames")),
	}, nil)
	out, err := Strip(in, MP4Video)
	if err != nil {
		t.Fatal(err)
	}
	if len(out) != len(in) {
		t.Fatalf("size changed: %d to %d", len(in), len(out))
	}
	for _, gone := range []string{"udta", "meta", "51.5N", "author", "top level"} {
		if bytes.Contains(out, []byte(gone)) {
			t.Errorf("%q is still in the file", gone)
		}
	}
	if !bytes.HasSuffix(out, box("mdat", []byte("frames"))) || bytes.Count(out, []byte("free")) != 3 {
		t.Errorf("the media moved or a box was not freed: %q", out)
	}
	if _, err := Strip(in[:len(in)-3], MP4Video); err == nil {
		t.Error("a cut box was accepted")
	}
	if got, _ := Strip(in, MP4Audio); !bytes.Equal(got, out) {
		t.Error("MP4 audio is stripped as MP4 video is")
	}
}

// TestStripMP3_AST_005 checks that an MP3 file loses its ID3v2 and ID3v1
// tags and keeps its frames.
// Verifies: AST-005, SRV-060.
func TestStripMP3_AST_005(t *testing.T) {
	t.Parallel()
	frames := bytes.Repeat([]byte{0xff, 0xfb, 0x90, 0x64}, 40)
	tag2 := append([]byte("ID3\x04\x00\x00\x00\x00\x00\x0b"), []byte("TIT2author!")...)
	tag1 := append([]byte("TAG"), bytes.Repeat([]byte{'x'}, 125)...)
	out, err := Strip(bytes.Join([][]byte{tag2, frames, tag1}, nil), MP3)
	if err != nil || !bytes.Equal(out, frames) {
		t.Fatalf("got %d bytes, %v; want the %d bytes of frames", len(out), err, len(frames))
	}
	if _, err := Strip(append([]byte("ID3\x04\x00\x00\x00\x00\x7f\x7f"), frames...), MP3); err == nil {
		t.Error("an ID3 tag longer than the file was accepted")
	}
}
