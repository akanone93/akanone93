// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

// Command continuity-reader reads a continuity file as CONTINUITY.md describes it and lists what
// is to be paid to whom. It uses the standard library alone and shares no code with the system
// that wrote the file (RCV-016).
package main

import (
	"bytes"
	"crypto/aes"
	"crypto/cipher"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"flag"
	"fmt"
	"io"
	"math"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
)

type wanted struct {
	public    ed25519.PublicKey
	kid       string
	fileKey   []byte
	cell      string
	notBefore uint64
}

type owed struct {
	owner, currency, account string
	amount                   int64
}

var word = regexp.MustCompile(`^[A-Za-z0-9_-]+$`)

// header takes one line "name value" from the file and returns the value.
func header(rest *[]byte, name string) (string, error) {
	line, after, found := bytes.Cut(*rest, []byte("\n"))
	got, value, spaced := strings.Cut(string(line), " ")
	if !found || !spaced || got != name || !word.MatchString(value) {
		return "", fmt.Errorf("no line %q", name)
	}
	*rest = after
	return value, nil
}

func number(text string) (uint64, error) {
	n, err := strconv.ParseUint(text, 10, 64)
	if err != nil || strconv.FormatUint(n, 10) != text {
		return 0, errors.New("a number is not in its one form")
	}
	return n, nil
}

func signed(text string) (int64, error) {
	n, err := strconv.ParseInt(text, 10, 64)
	if err != nil || strconv.FormatInt(n, 10) != text {
		return 0, errors.New("a balance is not in its one form")
	}
	return n, nil
}

// unseal checks the signature over the whole file first, then opens the content.
func unseal(file []byte, w wanted) (string, error) {
	rest := file
	values := map[string]string{}
	for _, name := range []string{"wallet-continuity", "cell", "made", "kid", "length", "nonce"} {
		value, err := header(&rest, name)
		if err != nil {
			return "", err
		}
		values[name] = value
	}
	length, err := number(values["length"])
	if err != nil || len(rest) < ed25519.SignatureSize || length != uint64(len(rest)-ed25519.SignatureSize) {
		return "", errors.New("the file is shortened or lengthened")
	}
	body, signature := file[:len(file)-ed25519.SignatureSize], file[len(file)-ed25519.SignatureSize:]
	if values["kid"] != w.kid || !ed25519.Verify(w.public, body, signature) {
		return "", errors.New("not signed by the present key")
	}
	made, err := number(values["made"])
	if values["wallet-continuity"] != "1" || err != nil || values["cell"] != w.cell || made < w.notBefore {
		return "", errors.New("another form, another cell or an old file")
	}
	nonce, err := hex.DecodeString(values["nonce"])
	if err != nil || len(nonce) != 12 {
		return "", errors.New("no nonce")
	}
	block, err := aes.NewCipher(w.fileKey)
	if err != nil {
		return "", err
	}
	gcm, err := cipher.NewGCM(block)
	if err != nil {
		return "", err
	}
	// The associated data is the header without its last line, the nonce.
	head := body[:len(body)-int(length)-len("nonce \n")-len(values["nonce"])]
	plain, err := gcm.Open(nil, nonce, rest[:length], head)
	if err != nil {
		return "", errors.New("the content does not open with this key")
	}
	return string(plain), nil
}

type total struct {
	wallets uint64
	sum     int64
}

func add(a, b int64) (int64, error) {
	if (b > 0 && a > math.MaxInt64-b) || (b < 0 && a < math.MinInt64-b) {
		return 0, errors.New("a sum is too large")
	}
	return a + b, nil
}

// parse checks every line, the count of lines and the sum of every currency.
func parse(plain string) ([]owed, map[string]total, error) {
	lines := strings.Split(plain, "\n")
	if len(lines) < 2 || lines[len(lines)-1] != "" || lines[len(lines)-2] != fmt.Sprintf("end %d", len(lines)-2) {
		return nil, nil, errors.New("the end is missing: not complete")
	}
	var wallets []owed
	seen, counted, told := map[string]bool{}, map[string]total{}, map[string]total{}
	for _, line := range lines[:len(lines)-2] {
		f := strings.Split(line, " ")
		switch {
		case f[0] == "wallet" && len(f) == 5 && len(told) == 0 && !seen[f[1]]:
			amount, err := signed(f[4])
			if err != nil || !word.MatchString(f[2]) {
				return nil, nil, errors.New("a wallet line has another form")
			}
			t := counted[f[3]]
			if t.sum, err = add(t.sum, amount); err != nil {
				return nil, nil, err
			}
			t.wallets++
			counted[f[3]], seen[f[1]] = t, true
			wallets = append(wallets, owed{owner: f[2], currency: f[3], account: f[1], amount: amount})
		case f[0] == "move" && len(f) == 6 && len(told) == 0 && len(wallets) > 0:
			_, atErr := number(f[2])
			_, amountErr := number(f[4])
			if atErr != nil || amountErr != nil || (f[3] != "in" && f[3] != "out") {
				return nil, nil, errors.New("a movement line has another form")
			}
		case f[0] == "total" && len(f) == 4:
			n, nErr := number(f[2])
			sum, sumErr := signed(f[3])
			if _, twice := told[f[1]]; twice || nErr != nil || sumErr != nil {
				return nil, nil, errors.New("a total line has another form")
			}
			told[f[1]] = total{n, sum}
		default:
			return nil, nil, errors.New("a line that the description does not know")
		}
	}
	if len(told) != len(counted) {
		return nil, nil, errors.New("a total is missing or too many")
	}
	for currency, t := range counted {
		if told[currency] != t {
			return nil, nil, errors.New("the wallets do not give the total")
		}
	}
	return wallets, told, nil
}

// pay records the payout of a cell, once: the record is made only if there is none.
func pay(register, cell string, file []byte, wallets []owed, totals map[string]total, out io.Writer) error {
	digest := sha256.Sum256(file)
	record, err := os.OpenFile(filepath.Join(register, cell), os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
	if err != nil {
		return errors.New("this cell has been paid out already, or the register cannot be written")
	}
	_, writeErr := fmt.Fprintf(record, "%x\n", digest)
	if err := errors.Join(writeErr, record.Sync(), record.Close()); err != nil {
		return err
	}
	for _, w := range wallets {
		verb, amount := "pay", w.amount
		if amount == 0 {
			continue
		}
		if amount < 0 {
			verb = "owes"
		}
		fmt.Fprintf(out, "%s %s %s %d %s\n", verb, w.owner, w.currency, amount, w.account)
	}
	for currency, t := range totals {
		fmt.Fprintf(out, "total %s %d %d\n", currency, t.wallets, t.sum)
	}
	return nil
}

func run(args []string, out io.Writer) error {
	flags := flag.NewFlagSet("continuity-reader", flag.ContinueOnError)
	path := flags.String("file", "", "the continuity file")
	public := flags.String("public", "", "the present public signing key, hex")
	kid := flags.String("kid", "", "the name of that key")
	keyPath := flags.String("key", "", "a file with the 32 bytes of the file key")
	cell := flags.String("cell", "", "the cell")
	notBefore := flags.Uint64("not-before", 0, "refuse a file made before, in ms")
	register := flags.String("register", "", "the folder that remembers what was paid")
	if err := flags.Parse(args); err != nil {
		return err
	}
	key, err := hex.DecodeString(*public)
	if err != nil || len(key) != ed25519.PublicKeySize || *register == "" {
		return errors.New("a public key and a register are needed")
	}
	fileKey, err := os.ReadFile(*keyPath)
	if err != nil || len(fileKey) != 32 {
		return errors.New("the file key cannot be read")
	}
	file, err := os.ReadFile(*path)
	if err != nil {
		return errors.New("the file cannot be read")
	}
	plain, err := unseal(file, wanted{key, *kid, fileKey, *cell, *notBefore})
	if err != nil {
		return err
	}
	wallets, totals, err := parse(plain)
	if err != nil {
		return err
	}
	return pay(*register, *cell, file, wallets, totals, out)
}

func main() {
	if err := run(os.Args[1:], os.Stdout); err != nil {
		fmt.Fprintln(os.Stderr, "refused:", err)
		os.Exit(1)
	}
}
