// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package media

import (
	"encoding/binary"
	"fmt"
)

// mp4Metadata are the boxes of an MP4 file that hold metadata — titles,
// authors, locations, cover art, editing tools — rather than media.
var mp4Metadata = map[string]bool{"udta": true, "meta": true}

// mp4Containers are the boxes whose children may hold metadata boxes.
var mp4Containers = map[string]bool{"moov": true, "trak": true}

// stripMP4 removes the metadata of an MP4 file (SRV-060, ADR-0122): each
// `udta` and `meta` box at the top level, in `moov` or in a `trak` becomes
// a `free` box of the same size with its contents zeroed, so no other box
// moves and every sample offset stays right.
func stripMP4(data []byte) ([]byte, error) {
	out := append([]byte(nil), data...)
	if err := blankBoxes(out, 0, len(out)); err != nil {
		return nil, err
	}
	return out, nil
}

// blankBoxes walks the boxes of data[from:to].
func blankBoxes(data []byte, from, to int) error {
	for p := from; p < to; {
		if to-p < 8 {
			return fmt.Errorf("media: an MP4 box header is cut at byte %d", p)
		}
		size, head := int(binary.BigEndian.Uint32(data[p:])), 8
		switch size {
		case 0:
			size = to - p
		case 1:
			if to-p < 16 {
				return fmt.Errorf("media: an MP4 box header is cut at byte %d", p)
			}
			large := binary.BigEndian.Uint64(data[p+8:])
			if large > uint64(to-p) { //nolint:gosec // G115: at least 16, checked above
				return fmt.Errorf("media: an MP4 box at byte %d runs past its parent", p)
			}
			size, head = int(large), 16 //nolint:gosec // G115: at most to-p, checked above
		}
		if size < head || size > to-p {
			return fmt.Errorf("media: an MP4 box at byte %d has a bad size", p)
		}
		kind := data[p+4 : p+8]
		switch {
		case mp4Metadata[string(kind)]:
			copy(kind, "free")
			clear(data[p+head : p+size])
		case mp4Containers[string(kind)]:
			if err := blankBoxes(data, p+head, p+size); err != nil {
				return err
			}
		}
		p += size
	}
	return nil
}

// stripMP3 removes the ID3 tags of an MP3 file (SRV-060, ADR-0122): every
// ID3v2 tag before the audio and the ID3v1 tag after it.
func stripMP3(data []byte) ([]byte, error) {
	start := 0
	for len(data)-start >= 10 && string(data[start:start+3]) == "ID3" {
		s := data[start+6 : start+10]
		if (s[0]|s[1]|s[2]|s[3])&0x80 != 0 {
			return nil, fmt.Errorf("media: an ID3 tag has a bad size")
		}
		n := 10 + (int(s[0])<<21 | int(s[1])<<14 | int(s[2])<<7 | int(s[3]))
		if data[start+5]&0x10 != 0 {
			n += 10 // the footer
		}
		if start+n > len(data) {
			return nil, fmt.Errorf("media: an ID3 tag runs past the file")
		}
		start += n
	}
	end := len(data)
	if end-start >= 128 && string(data[end-128:end-125]) == "TAG" {
		end -= 128
	}
	return append([]byte(nil), data[start:end]...), nil
}
