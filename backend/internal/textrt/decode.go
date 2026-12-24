// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"fmt"
	"math/big"
	"reflect"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// decoder turns the sections of one bundle into models. The first problem
// is kept in err and every later call returns empty values, so that the code
// that reads a table stays a plain list of its fields.
type decoder struct {
	b     *bundle.Bundle
	owner *ownerModel
	// strings is the table shared by the plugin-wide sections.
	strings  []string
	programs map[uint64]*program
	styles   map[uint64]*fbs.Style
	// values are the styles read so far; nil marks one being read, which
	// finds a style that contains itself.
	values map[uint64]*valueModel
	types  map[string]*pxl.Type
	// size is about how much memory the models take.
	size int64
	err  error
}

// table reads values whose strings are in one string table: a page's or
// component's own, or the bundle's.
type table struct {
	*decoder
	strings []string
}

// fail keeps the first problem.
func (d *decoder) fail(format string, args ...any) {
	if d.err == nil {
		d.err = &plxerr.Error{
			Code:    plxerr.BundleMalformed,
			Message: fmt.Sprintf("bundle %q: ", d.owner.key) + fmt.Sprintf(format, args...),
		}
	}
}

// alloc makes a model and counts its size.
func alloc[T any](d *decoder) *T {
	d.size += sizeOf[T]()
	return new(T)
}

func sizeOf[T any]() int64 {
	return int64(reflect.TypeFor[T]().Size()) //nolint:gosec // The size of a type is small.
}

// items reads a vector of tables.
func items[T any](n int, get func(*T, int) bool) []*T {
	out := make([]*T, 0, n)
	for i := range n {
		x := new(T)
		if get(x, i) {
			out = append(out, x)
		}
	}
	return out
}

// idOf is the canonical text of a UUID, or empty for none.
func idOf(u *fbs.Uuid) string {
	if u == nil {
		return ""
	}
	h := fmt.Sprintf("%016x%016x", u.Hi(), u.Lo())
	return h[:8] + "-" + h[8:12] + "-" + h[12:16] + "-" + h[16:20] + "-" + h[20:]
}

// single finds the only section of a kind.
func (d *decoder) single(k bundle.SectionKind) (bundle.Section, bool) {
	for _, s := range d.b.Sections {
		if s.Kind == k {
			return s, true
		}
	}
	return bundle.Section{}, false
}

func millis(ms uint32) time.Duration { return time.Duration(ms) * time.Millisecond }

// newDecoder reads what the other sections refer to: strings, programs,
// styles and types. shared are the types of the app, which a plugin's
// documents may name too.
func newDecoder(b *bundle.Bundle, owner *ownerModel, shared map[string]pxl.TypeSpec) (*decoder, map[string]pxl.TypeSpec) {
	d := &decoder{
		b: b, owner: owner,
		programs: map[uint64]*program{}, styles: map[uint64]*fbs.Style{}, values: map[uint64]*valueModel{}, types: map[string]*pxl.Type{},
	}
	if s, ok := d.single(bundle.SectionStrings); ok {
		t := fbs.GetRootAsStrings(s.Data, 0)
		d.strings = d.stringTable(t.StringsLength(), t.Strings)
	}
	if s, ok := d.single(bundle.SectionPXL); ok {
		d.readPrograms(fbs.GetRootAsPrograms(s.Data, 0))
	}
	if s, ok := d.single(bundle.SectionStyles); ok {
		t := fbs.GetRootAsStyles(s.Data, 0)
		for _, st := range items(t.StylesLength(), t.Styles) {
			d.styles[st.Id()] = st
		}
	}
	declared := map[string]pxl.TypeSpec{}
	if s := d.schemas(); s != nil {
		declared = d.table().typeDecls(s)
	}
	spec := pxl.EnvSpec{Types: registryTypes()}
	for _, m := range []map[string]pxl.TypeSpec{shared, declared} {
		for k, v := range m {
			spec.Types[k] = v
		}
	}
	env, err := pxl.NewEnv(spec)
	if err != nil {
		d.fail("its types do not resolve")
	}
	owner.types = env
	return d, declared
}

// table reads values of the plugin-wide sections.
func (d *decoder) table() table { return table{decoder: d, strings: d.strings} }

func (d *decoder) schemas() *fbs.Schemas {
	s, ok := d.single(bundle.SectionSchemas)
	if !ok {
		return nil
	}
	return fbs.GetRootAsSchemas(s.Data, 0)
}

func (d *decoder) stringTable(n int, get func(int) []byte) []string {
	out := make([]string, n)
	for i := range out {
		out[i] = string(get(i))
		d.size += int64(len(out[i])) + sizeOf[string]()
	}
	return out
}

func (d *decoder) readPrograms(t *fbs.Programs) {
	for _, p := range items(t.ProgramsLength(), t.Programs) {
		code := append([]byte(nil), p.CodeBytes()...)
		prog, err := pxl.Decode(code)
		if err != nil {
			d.fail("program %d does not decode", p.Id())
			return
		}
		d.programs[p.Id()] = newProgram(prog)
		d.size += 4 * int64(len(code))
	}
}

// program finds a program; zero is none.
func (d *decoder) program(id uint64) *program {
	if id == 0 {
		return nil
	}
	p, ok := d.programs[id]
	if !ok {
		d.fail("no program %d", id)
	}
	return p
}

// registryTypes are the types every document may name, as the compiler
// declares them.
func registryTypes() map[string]pxl.TypeSpec {
	out := map[string]pxl.TypeSpec{}
	for _, vt := range registry.ValueTypes() {
		spec := pxl.TypeSpec{Fields: map[string]string{}}
		for _, f := range vt.Fields {
			spec.Fields[f.Name] = f.Type
			if !f.Required {
				spec.Optional = append(spec.Optional, f.Name)
			}
		}
		out[vt.Name] = spec
	}
	for _, e := range registry.Enums() {
		var spec pxl.TypeSpec
		for _, v := range e.Values {
			spec.Enum = append(spec.Enum, v.Name)
		}
		out[e.Name] = spec
	}
	return out
}

func (t table) typeDecls(s *fbs.Schemas) map[string]pxl.TypeSpec {
	out := map[string]pxl.TypeSpec{}
	for _, d := range items(s.TypesLength(), s.Types) {
		if d.MembersLength() > 0 {
			var spec pxl.TypeSpec
			for i := range d.MembersLength() {
				spec.Enum = append(spec.Enum, t.str(d.Members(i)))
			}
			out[t.str(d.Name())] = spec
			continue
		}
		spec := pxl.TypeSpec{Fields: map[string]string{}}
		for _, f := range items(d.FieldsLength(), d.Fields) {
			spec.Fields[t.str(f.Name())] = t.str(f.Type())
		}
		out[t.str(d.Name())] = spec
	}
	return out
}

// str is the string at an index.
func (t table) str(i uint32) string {
	if int(i) >= len(t.strings) {
		if i != 0 {
			t.fail("string %d is outside its table", i)
		}
		return ""
	}
	return t.strings[i]
}

// typ resolves the type expression at an index. One that names a type
// parameter of a component stays nil.
func (t table) typ(i uint32) *pxl.Type {
	src := t.str(i)
	if known, ok := t.types[src]; ok || src == "" || t.err != nil {
		return known
	}
	parsed, err := t.owner.types.ParseType(src)
	if err != nil {
		parsed = nil
	}
	t.types[src] = parsed
	return parsed
}

// value reads a value; nil for none.
func (t table) value(v *fbs.Value) *valueModel {
	if v == nil || t.err != nil {
		return nil
	}
	m := alloc[valueModel](t.decoder)
	switch v.Kind() {
	case fbs.ValueKindList:
		m.kind = valueList
		for _, x := range items(v.ItemsLength(), v.Items) {
			m.items = append(m.items, t.value(x))
		}
	case fbs.ValueKindMap, fbs.ValueKindObject:
		m.kind = valueObject
		m.entries = t.entries(v, nil)
	case fbs.ValueKindStyle:
		return t.style(uint64(v.I())) //nolint:gosec // The same 64 bits as an unsigned ID.
	case fbs.ValueKindExpr:
		m.kind = valueBinding
		m.program = t.program(uint64(v.I())) //nolint:gosec // The same 64 bits as an unsigned ID.
	case fbs.ValueKindToken:
		m.kind, m.name = valueToken, t.str(v.S())
	case fbs.ValueKindTranslation:
		m.kind, m.name = valueTranslation, idOf(v.Uuid(nil))
		m.entries = t.entries(v, nil)
	case fbs.ValueKindAsset:
		m.kind, m.name = valueAsset, idOf(v.Uuid(nil))
		m.literal = m.name
	case fbs.ValueKindRoute:
		m.kind, m.name = valueRoute, t.str(v.S())
		m.literal = m.name
	default:
		m.literal = t.scalar(v)
	}
	m.fold()
	return m
}

// entries reads the entries of a map or an object. names gives the fields
// of a registry value type by their permanent IDs; without it the keys are
// strings.
func (t table) entries(v *fbs.Value, names map[uint32]string) []entryModel {
	out := make([]entryModel, 0, v.EntriesLength())
	for _, e := range items(v.EntriesLength(), v.Entries) {
		name, ok := names[e.Key()]
		if !ok {
			name = t.str(e.Key())
		}
		out = append(out, entryModel{id: e.Key(), name: name, value: t.value(e.Value(nil))})
	}
	return out
}

// style reads an object of the styles section, which many values share.
func (t table) style(id uint64) *valueModel {
	if m, ok := t.values[id]; ok {
		if m == nil {
			t.fail("style %d contains itself", id)
		}
		return m
	}
	s, ok := t.styles[id]
	if !ok {
		t.fail("no style %d", id)
		return nil
	}
	t.values[id] = nil
	shared := t.table()
	v := s.Value(nil)
	var m *valueModel
	if v != nil && v.Kind() == fbs.ValueKindObject {
		m = alloc[valueModel](t.decoder)
		m.kind = valueObject
		m.entries = shared.entries(v, fieldNames(s.Type()))
		m.fold()
	} else {
		m = shared.value(v)
	}
	t.values[id] = m
	return m
}

// fieldNames are the fields of a registry value type by permanent ID.
func fieldNames(typ uint32) map[uint32]string {
	for _, vt := range registry.ValueTypes() {
		if vt.ID != typ {
			continue
		}
		out := make(map[uint32]string, len(vt.Fields))
		for _, f := range vt.Fields {
			out[f.ID] = f.Name
		}
		return out
	}
	return nil
}

// scalar reads a value that stands for itself. A registry enum is its
// permanent value ID, as on a device; an enum a document declares is the
// name of its member.
func (t table) scalar(v *fbs.Value) pxl.Value {
	const microsPerMilli = 1000
	switch v.Kind() {
	case fbs.ValueKindNull:
		return nil
	case fbs.ValueKindBool:
		return v.I() != 0
	case fbs.ValueKindInt:
		return v.I()
	case fbs.ValueKindDouble:
		return v.D()
	case fbs.ValueKindString:
		return t.str(v.S())
	case fbs.ValueKindDecimal:
		return t.decimal(v)
	case fbs.ValueKindMoney:
		return pxl.Money{Amount: t.decimal(v), Currency: t.str(v.S())}
	case fbs.ValueKindDate:
		return pxl.Date(v.I())
	case fbs.ValueKindDateTime:
		return pxl.DateTime{Millis: v.I() / microsPerMilli, Offset: int32(v.Offset())}
	case fbs.ValueKindDuration:
		return pxl.Duration(v.I() / microsPerMilli)
	case fbs.ValueKindColor:
		argb := uint32(v.I()) //nolint:gosec // The field holds 32 bits.
		return pxl.Color(argb<<8 | argb>>24)
	case fbs.ValueKindEnum:
		if v.S() != 0 {
			return t.str(v.S())
		}
		return v.I()
	default:
		t.fail("a value of kind %d, which this runtime does not know", v.Kind())
		return nil
	}
}

// decimal reads the two's-complement digits of a decimal or an amount.
func (t table) decimal(v *fbs.Value) decimal.Decimal {
	raw := v.UnscaledBytes()
	n := new(big.Int).SetBytes(raw)
	if len(raw) > 0 && raw[0]&0x80 != 0 {
		n.Sub(n, new(big.Int).Lsh(big.NewInt(1), uint(8*len(raw))))
	}
	d, err := decimal.Parse(scaled(n, int(v.Scale())))
	if err != nil {
		t.fail("a decimal out of range")
	}
	return d
}

// scaled writes n divided by ten to the power of scale. A scale no decimal
// has gives a text that does not parse, instead of a string of that length.
func scaled(n *big.Int, scale int) string {
	const maxScale = 1 << 10
	if scale > maxScale {
		return ""
	}
	sign, digits := "", new(big.Int).Abs(n).String()
	if n.Sign() < 0 {
		sign = "-"
	}
	if scale == 0 {
		return sign + digits
	}
	digits = fmt.Sprintf("%0*s", scale+1, digits)
	cut := len(digits) - scale
	return sign + digits[:cut] + "." + digits[cut:]
}

// tightened is the installation's limits with the lower ones the app was
// compiled with (LIM-004).
func tightened(set limits.Set, meta *fbs.Meta) limits.Set {
	for _, l := range items(meta.LimitsLength(), meta.Limits) {
		k := limits.Key(l.Key())
		if _, ok := limits.Lookup(k); !ok || l.Value() >= set.Get(k) {
			continue
		}
		if tighter, err := set.Tighten(k, limits.ScopeApp, l.Value()); err == nil {
			set = tighter
		}
	}
	return set
}

// pxlLimits reads the limits of one evaluation.
func pxlLimits(set limits.Set, meta *fbs.Meta) pxl.Limits {
	return pxl.LimitsFrom(tightened(set, meta))
}
