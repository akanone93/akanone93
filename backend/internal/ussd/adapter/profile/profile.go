// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package profile holds what differs between operators' connections, as data
// (USSD-003, ADR-0129). The source of the profiles is schema/ussd/profiles;
// `make gen` copies them here so that the server needs no file system access.
package profile

import (
	"bytes"
	"embed"
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"maps"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

//go:embed profiles/*.json
var files embed.FS

// The types a field can have.
const (
	TypeString   = "string"
	TypeInteger  = "integer"
	TypeBoolean  = "boolean"
	TypeDuration = "duration"
	TypeSecret   = "secret"
)

// Profile describes one kind of connection.
type Profile struct {
	ID          string `json:"id"`
	Title       string `json:"title"`
	Description string `json:"description"`
	Kind        string `json:"kind"`
	// Country is empty for a profile that is not tied to one; CountryOf says
	// what counts then.
	Country      string   `json:"country,omitempty"`
	Capabilities []string `json:"capabilities"`
	Limits       Limits   `json:"limits"`
	Fields       []Field  `json:"fields"`
	// HTTP is how the operator's requests and replies look.
	HTTP *HTTPMapping `json:"http,omitempty"`
	// SMPP is read by the SMPP adapter, which owns its form.
	SMPP json.RawMessage `json:"smpp,omitempty"`
}

// Limits lower the registry's budgets; zero keeps them (USSD-016).
type Limits struct {
	CharsGsm   int `json:"charsGsm,omitempty"`
	CharsUcs2  int `json:"charsUcs2,omitempty"`
	ResponseMs int `json:"responseMs,omitempty"`
	SessionMs  int `json:"sessionMs,omitempty"`
}

// Field is a value an administrator fills in for a connection.
type Field struct {
	Name        string `json:"name"`
	Label       string `json:"label"`
	Description string `json:"description"`
	Type        string `json:"type"`
	Required    bool   `json:"required,omitempty"`
	Default     string `json:"default,omitempty"`
}

// HTTPMapping says where an event's parts are in a request and how a screen
// is written back. A string of the form ${name} stands for a field's value.
type HTTPMapping struct {
	Request RequestMapping `json:"request"`
	Events  EventMapping   `json:"events"`
	// TextMode is "last" or "cumulative" (all replies joined by "*").
	TextMode string       `json:"textMode"`
	Reply    ReplyMapping `json:"reply"`
	// EndPath is the last path segment of a separate end-of-session callback.
	EndPath  string           `json:"endPath,omitempty"`
	Delivery *DeliveryMapping `json:"delivery,omitempty"`
}

// RequestMapping names the fields of a request; dot paths reach into JSON and
// XML documents, below the XML root element.
type RequestMapping struct {
	// Format is "json", "xml", "form" or "query".
	Format   string `json:"format"`
	Session  string `json:"session"`
	MSISDN   string `json:"msisdn"`
	Code     string `json:"code,omitempty"`
	Text     string `json:"text"`
	Sequence string `json:"sequence,omitempty"`
	Type     string `json:"type,omitempty"`
	Network  string `json:"network,omitempty"`
}

// EventMapping tells the kinds of events apart: by the values of the type
// field, and without one by the first request of a session.
type EventMapping struct {
	Begin    string `json:"begin,omitempty"`
	Continue string `json:"continue,omitempty"`
	End      string `json:"end,omitempty"`
	Abort    string `json:"abort,omitempty"`
	// FirstRequest is "emptyText" or "flag".
	FirstRequest string `json:"firstRequest,omitempty"`
	Flag         string `json:"flag,omitempty"`
	FlagValue    string `json:"flagValue,omitempty"`
}

// ReplyMapping is the shape of the answer.
type ReplyMapping struct {
	// Format is "json", "xml", "form" or "text".
	Format         string `json:"format"`
	TextField      string `json:"textField,omitempty"`
	ActionField    string `json:"actionField,omitempty"`
	ContinueValue  string `json:"continueValue,omitempty"`
	EndValue       string `json:"endValue,omitempty"`
	ContinuePrefix string `json:"continuePrefix,omitempty"`
	EndPrefix      string `json:"endPrefix,omitempty"`
	// Root is the root element of an XML reply.
	Root        string            `json:"root,omitempty"`
	ContentType string            `json:"contentType,omitempty"`
	Headers     map[string]string `json:"headers,omitempty"`
}

// DeliveryMapping reads the operator's delivery reports, which arrive as
// forms. States maps the operator's words to "pending", "delivered" or
// "failed".
type DeliveryMapping struct {
	Path   string            `json:"path"`
	ID     string            `json:"id"`
	Status string            `json:"status"`
	Reason string            `json:"reason,omitempty"`
	States map[string]string `json:"states"`
}

// Load returns every profile, ordered by ID.
func Load() ([]Profile, error) {
	return load(files)
}

func load(fsys fs.FS) ([]Profile, error) {
	names, err := fs.Glob(fsys, "profiles/*.json")
	if err != nil {
		return nil, fmt.Errorf("profile.Load: %w", err)
	}
	profiles := make([]Profile, 0, len(names))
	for _, name := range names {
		data, err := fs.ReadFile(fsys, name)
		if err != nil {
			return nil, fmt.Errorf("profile.Load: %w", err)
		}
		p, err := parse(data)
		if err != nil {
			return nil, fmt.Errorf("profile.Load: %s: %w", name, err)
		}
		if name != "profiles/"+p.ID+".json" {
			return nil, fmt.Errorf("profile.Load: %s holds the profile %q", name, p.ID)
		}
		profiles = append(profiles, p)
	}
	return profiles, nil
}

// parse reads one profile and refuses keys it does not know, so that a
// misspelt setting cannot silently do nothing.
func parse(data []byte) (Profile, error) {
	var p Profile
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&p); err != nil {
		return Profile{}, fmt.Errorf("decode: %w", err)
	}
	if _, err := dec.Token(); err != io.EOF {
		return Profile{}, fmt.Errorf("data after the profile")
	}
	return p, nil
}

// Lookup returns the profile with the ID.
func Lookup(id string) (Profile, error) {
	all, err := Load()
	if err != nil {
		return Profile{}, err
	}
	for _, p := range all {
		if p.ID == id {
			return p, nil
		}
	}
	return Profile{}, plxerr.New(plxerr.InvalidFormat, "there is no gateway profile with this name")
}

// Validate checks what an administrator filled in: every name is a field of
// the profile, secrets and plain values are not mixed, required fields are
// set and each value has its type. No value appears in an error.
func Validate(p Profile, values, secrets map[string]string) error {
	fields := make(map[string]Field, len(p.Fields))
	for _, f := range p.Fields {
		fields[f.Name] = f
	}
	for _, set := range []struct {
		values map[string]string
		secret bool
	}{{values, false}, {secrets, true}} {
		for _, name := range slices.Sorted(maps.Keys(set.values)) {
			f, ok := fields[name]
			if !ok || (f.Type == TypeSecret) != set.secret {
				return plxerr.New(plxerr.InvalidFormat, "the profile %s has no such %s field as one given", p.ID, kindOf(set.secret))
			}
			if !typed(f.Type, set.values[name]) {
				return plxerr.New(plxerr.InvalidFormat, "the field %s is not of type %s", f.Name, f.Type)
			}
		}
	}
	for _, f := range p.Fields {
		if f.Required && f.Default == "" && values[f.Name] == "" && secrets[f.Name] == "" {
			return plxerr.New(plxerr.InvalidFormat, "the field %s is required", f.Name)
		}
	}
	return nil
}

func kindOf(secret bool) string {
	if secret {
		return "secret"
	}
	return "plain"
}

func typed(kind, v string) bool {
	if v == "" {
		return true
	}
	switch kind {
	case TypeInteger:
		n, err := strconv.ParseInt(v, 10, 32)
		return err == nil && n >= 0
	case TypeBoolean:
		return v == "true" || v == "false"
	case TypeDuration:
		d, err := time.ParseDuration(v)
		return err == nil && d >= 0
	}
	return true
}

// fieldCountry is the field of a profile without a country of its own.
const fieldCountry = "country"

// CountryOf returns the country of a connection: the profile's, else the one
// filled in. It is "" when neither names one; callers' numbers then need
// their calling code.
func (p Profile) CountryOf(values map[string]string) string {
	if p.Country != "" {
		return p.Country
	}
	return p.Value(values, fieldCountry)
}

// Value returns what a field holds: the configured value, else the default.
func (p Profile) Value(values map[string]string, name string) string {
	if v := values[name]; v != "" {
		return v
	}
	for _, f := range p.Fields {
		if f.Name == name {
			return f.Default
		}
	}
	return ""
}

// Mapping returns the profile's HTTP mapping with every ${name} replaced by
// the field's value.
func (p Profile) Mapping(values map[string]string) (HTTPMapping, error) {
	if p.HTTP == nil {
		return HTTPMapping{}, plxerr.New(plxerr.InvalidFormat, "the profile %s has no HTTP mapping", p.ID)
	}
	m := *p.HTTP
	r, e, a := &m.Request, &m.Events, &m.Reply
	for _, s := range []*string{
		&r.Format, &r.Session, &r.MSISDN, &r.Code, &r.Text, &r.Sequence, &r.Type, &r.Network,
		&e.Begin, &e.Continue, &e.End, &e.Abort, &e.FirstRequest, &e.Flag, &e.FlagValue,
		&m.TextMode, &m.EndPath,
		&a.Format, &a.TextField, &a.ActionField, &a.ContinueValue, &a.EndValue,
		&a.ContinuePrefix, &a.EndPrefix, &a.Root, &a.ContentType,
	} {
		if name, ok := strings.CutPrefix(*s, "${"); ok {
			*s = p.Value(values, strings.TrimSuffix(name, "}"))
		}
	}
	return m, nil
}
