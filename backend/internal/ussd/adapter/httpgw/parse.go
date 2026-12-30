// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package httpgw

import (
	"bytes"
	"encoding/json"
	"encoding/xml"
	"errors"
	"io"
	"net/url"
	"strings"
)

// The bounds of a request's shape. They are part of the protocol, not of the
// limits registry: no gateway message is nested or wide like this.
const (
	maxDepth    = 16
	maxElements = 200
)

var errMalformed = errors.New("malformed request")

// fields are a request's values by name or dot path.
type fields map[string]string

// parseBody reads a request in one of the formats into fields. It refuses
// what has more than one reading, such as a name given twice.
func parseBody(format string, data []byte) (fields, error) {
	switch format {
	case "form", "query":
		return parseForm(string(data))
	case "json":
		return parseJSON(data)
	case "xml":
		return parseXML(data)
	}
	return nil, errMalformed
}

func parseForm(raw string) (fields, error) {
	values, err := url.ParseQuery(raw)
	if err != nil {
		return nil, errMalformed
	}
	out := make(fields, len(values))
	for name, v := range values {
		if len(v) != 1 {
			return nil, errMalformed
		}
		out[name] = v[0]
	}
	return out, nil
}

func parseJSON(data []byte) (fields, error) {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	first, err := dec.Token()
	if err != nil || first != json.Delim('{') {
		return nil, errMalformed
	}
	out := fields{}
	if err := jsonObject(dec, out, "", 1); err != nil {
		return nil, err
	}
	if _, err := dec.Token(); err != io.EOF {
		return nil, errMalformed
	}
	return out, nil
}

// jsonObject reads the members of an object whose brace is consumed.
func jsonObject(dec *json.Decoder, out fields, prefix string, depth int) error {
	seen := map[string]bool{}
	for dec.More() {
		key, err := dec.Token()
		name, ok := key.(string)
		if err != nil || !ok || seen[name] {
			return errMalformed
		}
		seen[name] = true
		if err := jsonValue(dec, out, prefix+name, depth); err != nil {
			return err
		}
	}
	_, err := dec.Token()
	if err != nil {
		return errMalformed
	}
	return nil
}

func jsonValue(dec *json.Decoder, out fields, path string, depth int) error {
	t, err := dec.Token()
	if err != nil {
		return errMalformed
	}
	switch v := t.(type) {
	case string:
		out[path] = v
	case json.Number:
		out[path] = v.String()
	case bool:
		out[path] = "false"
		if v {
			out[path] = "true"
		}
	case json.Delim:
		if depth >= maxDepth {
			return errMalformed
		}
		if v == '{' {
			return jsonObject(dec, out, path+".", depth+1)
		}
		// No mapping reaches into a list; it is read to be bounded.
		for dec.More() {
			if err := jsonValue(dec, fields{}, path, depth+1); err != nil {
				return err
			}
		}
		if _, err := dec.Token(); err != nil {
			return errMalformed
		}
	}
	return nil
}

// xmlState collects the values of an XML request by the element's path below
// the root; an attribute's path ends in "@" and its name.
type xmlState struct {
	out      fields
	path     []string
	text     []strings.Builder
	parent   []bool
	seen     map[string]bool
	elements int
	rooted   bool
}

// parseXML reads XML without a document type: a directive, which is where
// entities are declared, is refused, and only predefined entities resolve.
func parseXML(data []byte) (fields, error) {
	dec := xml.NewDecoder(bytes.NewReader(data)) //nolint:gosec // G709: declarations are refused below, and the body is bounded
	dec.Strict = true
	s := &xmlState{out: fields{}, seen: map[string]bool{}}
	for {
		t, err := dec.Token()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return nil, errMalformed
		}
		switch v := t.(type) {
		case xml.Directive:
			return nil, errMalformed
		case xml.ProcInst:
			if v.Target != "xml" {
				return nil, errMalformed
			}
		case xml.StartElement:
			if err := s.start(v); err != nil {
				return nil, err
			}
		case xml.CharData:
			if n := len(s.text); n > 0 {
				_, _ = s.text[n-1].Write(v) // it never fails
			}
		case xml.EndElement:
			s.end()
		}
	}
	if !s.rooted || len(s.text) != 0 {
		return nil, errMalformed
	}
	return s.out, nil
}

func (s *xmlState) start(v xml.StartElement) error {
	s.elements++
	if s.elements > maxElements || len(s.text) >= maxDepth || (s.rooted && len(s.text) == 0) {
		return errMalformed
	}
	s.rooted = true
	if n := len(s.parent); n > 0 {
		s.parent[n-1] = true
		s.path = append(s.path, v.Name.Local)
	}
	s.text = append(s.text, strings.Builder{})
	s.parent = append(s.parent, false)
	at := strings.Join(s.path, ".")
	if at != "" {
		if s.seen[at] {
			return errMalformed
		}
		s.seen[at] = true
		at += "."
	}
	for _, a := range v.Attr {
		s.out[at+"@"+a.Name.Local] = a.Value
	}
	return nil
}

func (s *xmlState) end() {
	n := len(s.text) - 1
	if !s.parent[n] && n > 0 {
		s.out[strings.Join(s.path, ".")] = strings.TrimSpace(s.text[n].String())
	}
	s.text, s.parent = s.text[:n], s.parent[:n]
	if n > 0 {
		s.path = s.path[:len(s.path)-1]
	}
}
