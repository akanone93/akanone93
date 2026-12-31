// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package confirm

import (
	"bytes"
	"crypto"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"math/big"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"golang.org/x/crypto/cryptobyte"
	"golang.org/x/crypto/cryptobyte/asn1"
)

var update = flag.Bool("update", false, "write the conformance vectors")

var vectorFile = filepath.Join("..", "..", "..", "schema", "testdata", "confirmation", "vectors.json")

// translationKey is the form schema/json/translation-keys.schema.json demands.
var translationKey = regexp.MustCompile(`^[a-z][a-z0-9]*([.-][a-z0-9]+)*$`)

var most = Limits{Rows: 12, Bytes: 8192}

// vectors is the shared file. Every reader accepts and refuses the same
// contents and values, and makes the same bytes.
type vectors struct {
	Comment  string          `json:"comment"`
	Rows     int             `json:"maxRows"`
	Bytes    int             `json:"maxBytes"`
	Contents []contentVector `json:"contents"`
	Values   []valueVector   `json:"values"`
	Evidence []evidence      `json:"evidence"`
}

type contentVector struct {
	Name    string   `json:"name"`
	Content string   `json:"content"`
	OK      bool     `json:"ok"`
	Words   []string `json:"words,omitempty"`
}

type valueVector struct {
	Type  Type   `json:"type"`
	Value string `json:"value"`
	OK    bool   `json:"ok"`
	// NFC marks a value that only a reader with the tables of Unicode's
	// normal forms can refuse.
	NFC bool `json:"needsNormalForm,omitempty"`
}

// evidence is a whole confirmation with everything that is computed on the way.
type evidence struct {
	Name        string `json:"name"`
	Purpose     string `json:"purpose,omitempty"`
	Application string `json:"application,omitempty"`
	Content     string `json:"content"`
	Title       string `json:"title"`
	Rows        []Line `json:"rows"`
	Shown       string `json:"shown"`
	Challenge   string `json:"challenge"`
	Signed      string `json:"signedBytesHex"`
	SignedHash  string `json:"signedHash"`
	PublicX     string `json:"publicKeyX"`
	PublicY     string `json:"publicKeyY"`
	Signature   string `json:"signature"`
}

// testKey is a key everybody can compute, so that no private key is stored.
func testKey(t *testing.T) *ecdsa.PrivateKey {
	t.Helper()
	d := sha256.Sum256([]byte("plux confirmation test key"))
	key, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), d[:])
	if err != nil {
		t.Fatal(err)
	}
	return key
}

func signES256(t *testing.T, key *ecdsa.PrivateKey, message []byte) []byte {
	t.Helper()
	digest := sha256.Sum256(message)
	der, err := key.Sign(nil, digest[:], crypto.SHA256)
	if err != nil {
		t.Fatal(err)
	}
	var r, s big.Int
	var inner cryptobyte.String
	in := cryptobyte.String(der)
	if !in.ReadASN1(&inner, asn1.SEQUENCE) || !inner.ReadASN1Integer(&r) || !inner.ReadASN1Integer(&s) {
		t.Fatal("no signature")
	}
	return append(r.FillBytes(make([]byte, 32)), s.FillBytes(make([]byte, 32))...)
}

func canonical(t *testing.T, c Content) string {
	t.Helper()
	b, err := c.Canonical(most)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func archive() Content {
	return Content{
		Act: "archive_delete", Ref: "arc_01jv0000000000000000000000", Until: "2026-12-31T12:00:00.000Z",
		Rows: []Row{{"name", TypeText, "Reports 2024"}, {"files", TypeNumber, "1284"}, {"kept_until", TypeDate, "2027-01-31"}},
	}
}

func every() Content {
	return Content{
		Act: "everything", Ref: "ref-1", For: "somebody:else", Hash: Hash(sha256.Sum256([]byte("a document"))), Until: "2026-12-31T23:59:59.999Z",
		Rows: []Row{
			{"amount", TypeAmount, "1250000.00 ETB"},
			{"to_account", TypeAccount, "CBETETAA 1000123456789"},
			{"to_name", TypeName, "አበበ ቢቂላ"},
			{"note", TypeText, "Größe <3 \"quoted\" & done"},
			{"count", TypeNumber, "12"},
			{"phone", TypePhone, "+251911223344"},
			{"day", TypeDate, "2026-12-22"},
			{"moment", TypeInstant, "2026-12-22T09:15:04.120Z"},
			{"interest", TypePercent, "1.5"},
			{"rhythm", TypeSchedule, "monthly;12;2027-12-31"},
			{"name_check", TypeCode, "not_checked"},
		},
	}
}

func contents(t *testing.T) []contentVector {
	t.Helper()
	good := canonical(t, archive())
	row := `{"key":"files","type":"number","value":"1284"}`
	out := []contentVector{
		{Name: "three rows", Content: good, OK: true},
		{Name: "every type and member", Content: canonical(t, every()), OK: true},
		{Name: "no rows", Content: canonical(t, Content{Act: "sign_in", Ref: "ses_1", Until: "2026-12-31T12:00:00.000Z"}), OK: true},
	}
	change := func(name, old, with string) {
		if strings.Count(good, old) != 1 {
			t.Fatalf("%s: %q stands there %d times", name, old, strings.Count(good, old))
		}
		out = append(out, contentVector{Name: name, Content: strings.Replace(good, old, with, 1)})
	}
	change("white space", `,"until"`, `, "until"`)
	change("another version", `"v":"1"`, `"v":"2"`)
	change("the version as a number", `"v":"1"`, `"v":1`)
	change("a value as a number", `"value":"1284"`, `"value":1284`)
	change("a member that is unknown", `"v":"1"`, `"title":"Delete","v":"1"`)
	change("a member with another case", `"act"`, `"Act"`)
	change("a member twice", `"v":"1"`, `"v":"1","v":"1"`)
	change("members in another order", `{"act":"archive_delete",`, `{"until":"2026-12-31T12:00:00.000Z","act":"archive_delete",`)
	change("no act", `"act":"archive_delete",`, ``)
	change("an act that is a sentence", `"archive_delete"`, `"Delete the archive"`)
	change("an empty reference", `"arc_01jv0000000000000000000000"`, `""`)
	change("an empty for", `"ref"`, `"for":"","ref"`)
	change("no reference", `"ref":"arc_01jv0000000000000000000000",`, ``)
	change("a hash with padding", `"ref"`, `"hash":"47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU=","ref"`)
	change("a hash with other last bits", `"ref"`, `"hash":"47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFV","ref"`)
	change("an end without milliseconds", `12:00:00.000Z`, `12:00:00Z`)
	change("an end in another zone", `12:00:00.000Z`, `12:00:00.000+03:00`)
	change("a type that is unknown", `"type":"number"`, `"type":"html"`)
	change("a value of another type", `"1284"`, `"many"`)
	change("one key twice", `"key":"files"`, `"key":"name"`)
	change("a row with a label", row, `{"key":"files","label":"Files","type":"number","value":"1284"}`)
	change("a row without a type", row, `{"key":"files","value":"1284"}`)
	change("a row that is nothing", row, `null`)
	change("a letter written as an escape", `Reports 2024`, `\u0052eports 2024`)
	many := archive()
	for i := range 10 {
		many.Rows = append(many.Rows, Row{"more_" + string(rune('a'+i)), TypeNumber, "1"})
	}
	raw, err := many.write()
	if err != nil {
		t.Fatal(err)
	}
	return append(out, contentVector{Name: "thirteen rows", Content: string(raw)}, contentVector{Name: "a list", Content: "[]"}, contentVector{Name: "nothing", Content: ""})
}

func values() []valueVector {
	out := []valueVector{}
	add := func(t Type, ok bool, vs ...string) {
		for _, v := range vs {
			out = append(out, valueVector{Type: t, Value: v, OK: ok})
		}
	}
	add(TypeAmount, true, "0.00 ETB", "0.50 EUR", "100 JPY", "1250000.00 ETB", "1.250 KWD", "300 XPA")
	add(TypeAmount, false, "", "5", "05.00 ETB", "1,250.00 ETB", "5.00 etb", "5.00  ETB", "5.00 ETB ", "-5.00 ETB", "+5.00 ETB", "5. ETB", ".50 ETB", "٥.00 ETB", "5.00\u00a0ETB")
	add(TypeAccount, true, "1000123456789", "CBETETAA 1000123456789", "K7QM4T2X9PW", "•••• 4821")
	add(TypeAccount, false, "", " 1000", "1000 ", "1000  12", "de89", "DE89-3704", "A\nB")
	add(TypeNumber, true, "0", "12")
	add(TypeNumber, false, "", "012", "1.5", "-1", "1e3")
	add(TypePhone, true, "+251911223344")
	add(TypePhone, false, "0911223344", "+0911223344", "+251 911 223344", "+12345", "+1234567890123456")
	add(TypeDate, true, "2026-12-22", "2024-02-29")
	add(TypeDate, false, "2026-2-1", "2026-02-29", "22.12.2026", "0000-01-01")
	add(TypeInstant, true, "2026-12-22T09:15:04.120Z")
	add(TypeInstant, false, "2026-12-22T09:15:04Z", "2026-12-22T24:00:00.000Z", "2026-12-22 09:15:04.120Z", "2026-12-22T09:15:04.120+00:00")
	add(TypePercent, true, "0", "1.5", "0.0001", "100")
	add(TypePercent, false, "1.50", "1.0", "1.00001", ".5", "1.5%")
	add(TypeSchedule, true, "once;-;-", "once;-;2027-01-01", "monthly;12;2027-12-31", "any;-;-")
	add(TypeSchedule, false, "once;2;-", "monthly", "monthly;0;-", "monthly;12;2027-13-01", "hourly;-;-", "monthly;12;-;-")
	add(TypeCode, true, "not_checked", "et", "1st")
	add(TypeCode, false, "", "Not checked", "a.b", "a-b", "_a", "a_", "a__b", strings.Repeat("a", 41))
	add(TypeName, true, "Abebe Bikila", "Müller & Söhne", "አበበ ቢቂላ", "أحمد", strings.Repeat("a", 200))
	add(TypeName, false, "", " A", "A ", "A  B", "A\nB", "A\u202eB", "A\u200bB", "A\ufeff", "\u0301A", "A\u00adB", "\u2800", "A\u2028B", "A\u00a0B", strings.Repeat("a", 201))
	add(TypeText, true, "salaries-12.csv", "1 < 2", strings.Repeat("ä", 140))
	add(TypeText, false, "a\tb", strings.Repeat("a", 141))
	return append(out, valueVector{Type: TypeName, Value: "Mu\u0308ller", NFC: true}, valueVector{Type: TypeText, Value: "\u212b", NFC: true})
}

func evidences(t *testing.T) []evidence {
	t.Helper()
	key := testKey(t)
	make1 := func(name, purpose, application, language, title string, c Content, rows []Line) evidence {
		content := []byte(canonical(t, c))
		shown, err := Shown{Release: "sha256:7f0c", Language: language, Lines: Hash(Lines(title, rows))}.Canonical()
		if err != nil {
			t.Fatal(err)
		}
		challenge := Challenge(purpose, application, content)
		if purpose == "" {
			// The platform's challenge is random; here it is one that everybody can compute.
			challenge = sha256.Sum256([]byte("a challenge of the platform"))
		}
		signed := Signed(challenge, content, shown)
		public, err := key.PublicKey.Bytes()
		if err != nil {
			t.Fatal(err)
		}
		b64 := base64.RawURLEncoding.EncodeToString
		return evidence{
			Name: name, Purpose: purpose, Application: application, Content: string(content), Title: title, Rows: rows, Shown: string(shown),
			Challenge: b64(challenge[:]), Signed: hex.EncodeToString(signed[:]), SignedHash: Hash(sha256.Sum256(signed[:])),
			PublicX: b64(public[1:33]), PublicY: b64(public[33:]), Signature: b64(signES256(t, key, signed[:])),
		}
	}
	return []evidence{
		make1("the application's challenge, English", "example confirmation 1", "app_1", "en", "Delete archive", archive(),
			[]Line{{"Name", "Reports 2024"}, {"Files", "1,284"}, {"Kept until", "January 31, 2027"}}),
		make1("the application's challenge, Arabic", "example confirmation 1", "app_1", "ar", "حذف الأرشيف", archive(),
			[]Line{{"الاسم", "Reports 2024"}, {"الملفات", "1,284"}, {"يُحفظ حتى", "31 يناير 2027"}}),
		make1("the platform's challenge", "", "", "en", "Sign in", Content{Act: "sign_in", Ref: "ses_1", Until: "2026-12-31T12:00:00.000Z"}, []Line{}),
	}
}

// Verifies: SEC-028.
// The vectors are what this package computes, and it reads them back: every
// other reader is tested against the same file.
func TestVectors_SEC_028(t *testing.T) {
	t.Parallel()
	want := vectors{
		Comment: "The general form of a confirmation (docs/reference/confirmation.md). Written by backend/internal/confirm: go test ./internal/confirm -update.",
		Rows:    most.Rows, Bytes: most.Bytes, Contents: contents(t), Values: values(), Evidence: evidences(t),
	}
	for i, v := range want.Contents {
		c, err := Parse([]byte(v.Content), most)
		if (err == nil) != v.OK {
			t.Errorf("%s: %v", v.Name, err)
		}
		if err != nil {
			if !errors.Is(err, ErrForm) || strings.Contains(err.Error(), "Reports") {
				t.Errorf("%s: %v", v.Name, err)
			}
			continue
		}
		want.Contents[i].Words = c.Words()
		if got := canonical(t, c); got != v.Content {
			t.Errorf("%s: written as %s", v.Name, got)
		}
	}
	for _, v := range want.Values {
		if v.Type.Accepts(v.Value) != v.OK {
			t.Errorf("%s %q: accepted %t", v.Type, v.Value, !v.OK)
		}
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(want); err != nil {
		t.Fatal(err)
	}
	if *update {
		if err := os.WriteFile(vectorFile, buf.Bytes(), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	got, err := os.ReadFile(vectorFile)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, buf.Bytes()) {
		t.Error("the vectors differ from what the package computes; run with -update and review the change")
	}
}

// Verifies: SEC-028.
// One byte changed in the content, the language, the release or a line gives
// other signed bytes, and so does another application or purpose.
func TestSignedBytesCoverEverything_SEC_028(t *testing.T) {
	t.Parallel()
	key := testKey(t)
	content := []byte(canonical(t, archive()))
	rows := []Line{{"Name", "Reports 2024"}}
	signed := func(purpose, app string, content []byte, release, language, title string) []byte {
		shown, err := Shown{Release: release, Language: language, Lines: Hash(Lines(title, rows))}.Canonical()
		if err != nil {
			t.Fatal(err)
		}
		out := Signed(Challenge(purpose, app, content), content, shown)
		return out[:]
	}
	base := signed("p", "app", content, "r1", "en", "Delete")
	sig := signES256(t, key, base)
	verify := func(message []byte) bool {
		digest := sha256.Sum256(message)
		return ecdsa.Verify(&key.PublicKey, digest[:], new(big.Int).SetBytes(sig[:32]), new(big.Int).SetBytes(sig[32:]))
	}
	if !verify(base) || len(base) != SignedSize {
		t.Fatal("the signature does not fit its own bytes")
	}
	other := bytes.Replace(content, []byte("1284"), []byte("1285"), 1)
	for name, message := range map[string][]byte{
		"content": signed("p", "app", other, "r1", "en", "Delete"), "release": signed("p", "app", content, "r2", "en", "Delete"),
		"language": signed("p", "app", content, "r1", "de", "Delete"), "line": signed("p", "app", content, "r1", "en", "Keep"),
		"application": signed("p", "apq", content, "r1", "en", "Delete"), "purpose": signed("q", "app", content, "r1", "en", "Delete"),
	} {
		if verify(message) {
			t.Errorf("a changed %s is still signed", name)
		}
	}
}

// Verifies: SEC-028.
func TestShown_SEC_028(t *testing.T) {
	t.Parallel()
	good := Shown{Release: "sha256:7f0c", Language: "de-AT", Lines: Hash(sha256.Sum256(nil))}
	b, err := good.Canonical()
	if err != nil {
		t.Fatal(err)
	}
	if got, err := ParseShown(b); err != nil || got != good {
		t.Errorf("%+v, %v", got, err)
	}
	for _, bad := range []string{
		"", "{}", " " + string(b), strings.Replace(string(b), "de-AT", "DE", 1), strings.Replace(string(b), "sha256:7f0c", "", 1),
		strings.Replace(string(b), `{"`, `{"a":"b","`, 1), strings.Replace(string(b), `"lines":"`, `"lines":"A`, 1),
	} {
		if _, err := ParseShown([]byte(bad)); !errors.Is(err, ErrForm) {
			t.Errorf("%q: %v", bad, err)
		}
	}
}

// Verifies: SEC-028.
// What is written is what is read; a content that would not be read is not
// written.
func TestCanonicalRefuses_SEC_028(t *testing.T) {
	t.Parallel()
	for name, change := range map[string]func(*Content){
		"an act": func(c *Content) { c.Act = "Delete" }, "a value": func(c *Content) { c.Rows[1].Value = "x" },
		"a reference": func(c *Content) { c.Ref = "" }, "somebody": func(c *Content) { c.For = "a b" },
		"a hash": func(c *Content) { c.Hash = "x" }, "an end": func(c *Content) { c.Until = "tomorrow" },
	} {
		c := archive()
		change(&c)
		if _, err := c.Canonical(most); !errors.Is(err, ErrForm) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := archive().Canonical(Limits{Rows: 12, Bytes: 100}); !errors.Is(err, ErrForm) {
		t.Errorf("too long: %v", err)
	}
	if _, err := Parse([]byte(canonical(t, archive())), Limits{Rows: 12, Bytes: 100}); !errors.Is(err, ErrForm) {
		t.Errorf("too long: %v", err)
	}
	if slices.ContainsFunc(Types, func(k Type) bool { return k.Accepts("\x00") }) || Type("html").Accepts("x") {
		t.Error("a control character or an unknown type is accepted")
	}
}

// FuzzParse: whatever is accepted is written back as the same bytes.
func FuzzParse(f *testing.F) {
	b, err := every().Canonical(most)
	if err != nil {
		f.Fatal(err)
	}
	f.Add(b)
	f.Add([]byte(`{"act":"a","ref":"r","rows":[],"until":"2026-12-31T12:00:00.000Z","v":"1"}`))
	f.Fuzz(func(t *testing.T, data []byte) {
		c, err := Parse(data, most)
		if err != nil {
			return
		}
		for _, w := range c.Words() {
			if !translationKey.MatchString(w) {
				t.Fatalf("%q is no translation key", w)
			}
		}
		if again, err := c.Canonical(most); err != nil || !bytes.Equal(again, data) {
			t.Fatalf("written as %q, %v", again, err)
		}
	})
}
