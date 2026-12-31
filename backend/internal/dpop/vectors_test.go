// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dpop

import (
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"encoding/json"
	"os"
	"strings"
	"testing"
	"time"
)

// Verifies: QA-003, SEC-021.
// The server accepts the proofs the runtime writes and refuses the others,
// by the vectors that the Dart runtime's test reads too.
func TestSharedVectors_QA_003(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile("../../../schema/testdata/dpop/vectors.json")
	if err != nil {
		t.Fatal(err)
	}
	var set struct {
		Now     int64 `json:"now"`
		Vectors []struct {
			Name        string `json:"name"`
			Method      string `json:"method"`
			URL         string `json:"url"`
			AccessToken string `json:"accessToken"`
			Header      string `json:"header"`
			Payload     string `json:"payload"`
			Signed      string `json:"signed"`
			Unsigned    bool   `json:"unsigned"`
			Accept      bool   `json:"accept"`
		} `json:"vectors"`
	}
	if err := json.Unmarshal(raw, &set); err != nil || len(set.Vectors) == 0 {
		t.Fatalf("%d vectors, %v", len(set.Vectors), err)
	}
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	point, err := key.PublicKey.Bytes()
	if err != nil {
		t.Fatal(err)
	}
	own := strings.NewReplacer("{x}", b64(point[1:33]), "{y}", b64(point[33:]))
	v := &Verifier{Now: func() time.Time { return time.Unix(set.Now, 0) }}
	for _, c := range set.Vectors {
		head := b64([]byte(own.Replace(c.Header))) + "."
		signed := c.Payload
		if c.Signed != "" {
			signed = c.Signed
		}
		sum := sha256.Sum256([]byte(head + b64([]byte(signed))))
		r, s, err := ecdsa.Sign(rand.Reader, key, sum[:])
		if err != nil {
			t.Fatal(err)
		}
		signature := b64(append(r.FillBytes(make([]byte, 32)), s.FillBytes(make([]byte, 32))...))
		if c.Unsigned {
			signature = ""
		}
		proof := head + b64([]byte(c.Payload)) + "." + signature
		_, err = v.Verify(proof, Expect{Method: c.Method, URL: c.URL, AccessToken: c.AccessToken, Window: time.Minute})
		if (err == nil) != c.Accept {
			t.Errorf("%s: %v, want accepted %v", c.Name, err, c.Accept)
		}
	}
}
