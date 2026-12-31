// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package program is the program plux-ussd-gateway: it reads the configuration
// of an institution's own USSD gateway, connects the operators and runs the gate
// (package securegw). It has no database.
//
// Specification: USSD-020, USSD-021; docs/guides/ussd-gateway.md.
package program

import (
	"bytes"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/x509"
	"encoding/base64"
	"encoding/pem"
	"errors"
	"fmt"
	"net/netip"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/goccy/go-yaml"

	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

// Config is the file of the gateway. Every key and secret is a file of its own,
// so that the configuration itself holds nothing secret.
type Config struct {
	// Listen is the address the operators call over HTTP, and Health that of the
	// probes and metrics, which only the institution reaches.
	Listen string    `yaml:"listen"`
	Health string    `yaml:"health"`
	TLS    ServerTLS `yaml:"tls"`
	Role   RoleLink  `yaml:"role"`
	// Application is who opens the envelopes.
	Application Application `yaml:"application"`
	Statement   Statement   `yaml:"statement"`
	Packs       Packs       `yaml:"packs"`
	Secret      Secret      `yaml:"secret"`
	Sessions    Sessions    `yaml:"sessions"`
	// FailureText ends a session that cannot go on, in the languages of the
	// institution's customers.
	FailureText string     `yaml:"failureText"`
	Operators   []Operator `yaml:"operators"`
}

// ServerTLS is the certificate of the listener and the authorities of the
// operators' certificates.
type ServerTLS struct {
	CertFile     string `yaml:"certFile"`
	KeyFile      string `yaml:"keyFile"`
	ClientCAFile string `yaml:"clientCAFile"`
}

// RoleLink is the connection to the ussd role.
type RoleLink struct {
	URL      string        `yaml:"url"`
	CertFile string        `yaml:"certFile"`
	KeyFile  string        `yaml:"keyFile"`
	CAFile   string        `yaml:"caFile"`
	Timeout  time.Duration `yaml:"timeout"`
}

// Application is the receiver of the secrets.
type Application struct {
	Name    string `yaml:"name"`
	KeyID   string `yaml:"keyId"`
	KeyFile string `yaml:"keyFile"`
}

// Statement is how the gateway signs.
type Statement struct {
	KeyID    string            `yaml:"keyId"`
	KeyFile  string            `yaml:"keyFile"`
	Type     string            `yaml:"type"`
	Issuer   string            `yaml:"issuer"`
	Audience []string          `yaml:"audience"`
	Members  map[string]string `yaml:"members"`
}

// Packs is the folder of the approved text packs and the platform's keys.
type Packs struct {
	Directory string            `yaml:"directory"`
	Keys      map[string]string `yaml:"keys"`
}

// Secret bounds the digits of a secret.
type Secret struct {
	Shortest int `yaml:"shortest"`
	Longest  int `yaml:"longest"`
}

// Sessions bounds the sessions of one process; without Most the registry does.
type Sessions struct {
	Most     int           `yaml:"most"`
	Lifetime time.Duration `yaml:"lifetime"`
}

// Operator is one connection, by the same profiles as in the server.
type Operator struct {
	ID       string            `yaml:"id"`
	Profile  string            `yaml:"profile"`
	Networks []string          `yaml:"networks"`
	Values   map[string]string `yaml:"values"`
	// SecretFiles holds the file of each secret field of the profile.
	SecretFiles map[string]string `yaml:"secretFiles"`
	// PathSecretFile holds the secret part of the address that a provider calls
	// which signs nothing: /ussd/v1/gateways/<id>/<secret>.
	PathSecretFile string `yaml:"pathSecretFile"`
}

// maxFile bounds the configuration and each key.
const maxFile = 1 << 20

func readFile(path string) ([]byte, error) {
	info, err := os.Stat(path)
	if err != nil {
		return nil, fmt.Errorf("read %s: %w", filepath.Base(path), err)
	}
	if info.Size() > maxFile {
		return nil, fmt.Errorf("%s is too large", filepath.Base(path))
	}
	data, err := os.ReadFile(path) //nolint:gosec // G304: a path of the institution's own configuration
	if err != nil {
		return nil, fmt.Errorf("read %s: %w", filepath.Base(path), err)
	}
	return data, nil
}

// Load reads the configuration. Paths are relative to its folder.
func Load(path string) (Config, error) {
	data, err := readFile(path)
	if err != nil {
		return Config{}, err
	}
	c := Config{
		Role:     RoleLink{Timeout: 8 * time.Second},
		Sessions: Sessions{Lifetime: 5 * time.Minute},
		Secret:   Secret{Shortest: 4, Longest: 12}, Statement: Statement{Type: sealed.DefaultType},
		FailureText: "Service unavailable. Please try again later.",
	}
	if err := yaml.NewDecoder(bytes.NewReader(data), yaml.Strict()).Decode(&c); err != nil {
		return Config{}, fmt.Errorf("the configuration: %w", err)
	}
	folder := filepath.Dir(path)
	for _, p := range []*string{
		&c.TLS.CertFile, &c.TLS.KeyFile, &c.TLS.ClientCAFile, &c.Role.CertFile, &c.Role.KeyFile, &c.Role.CAFile,
		&c.Application.KeyFile, &c.Statement.KeyFile, &c.Packs.Directory,
	} {
		*p = under(folder, *p)
	}
	for i := range c.Operators {
		o := &c.Operators[i]
		o.PathSecretFile = under(folder, o.PathSecretFile)
		for name, p := range o.SecretFiles {
			o.SecretFiles[name] = under(folder, p)
		}
	}
	return c, c.check()
}

func under(folder, path string) string {
	if path == "" || filepath.IsAbs(path) {
		return path
	}
	return filepath.Join(folder, path)
}

func (c Config) check() error {
	for name, v := range map[string]string{
		"listen": c.Listen, "tls.certFile": c.TLS.CertFile, "tls.keyFile": c.TLS.KeyFile,
		"role.url": c.Role.URL, "role.certFile": c.Role.CertFile, "role.keyFile": c.Role.KeyFile, "role.caFile": c.Role.CAFile,
		"application.name": c.Application.Name, "application.keyId": c.Application.KeyID, "application.keyFile": c.Application.KeyFile,
		"statement.keyId": c.Statement.KeyID, "statement.keyFile": c.Statement.KeyFile, "statement.issuer": c.Statement.Issuer,
		"packs.directory": c.Packs.Directory,
	} {
		if v == "" {
			return fmt.Errorf("the configuration lacks %s", name)
		}
	}
	if len(c.Operators) == 0 || len(c.Packs.Keys) == 0 {
		return errors.New("the configuration names no operator or no key of the platform")
	}
	seen := map[string]bool{}
	for _, o := range c.Operators {
		if o.ID == "" || strings.ContainsAny(o.ID, "/ ") || seen[o.ID] {
			return errors.New("every operator needs an id of its own")
		}
		seen[o.ID] = true
	}
	return nil
}

func (o Operator) networks() ([]netip.Prefix, error) {
	out := make([]netip.Prefix, 0, len(o.Networks))
	for _, n := range o.Networks {
		p, err := netip.ParsePrefix(n)
		if err != nil {
			return nil, fmt.Errorf("the operator %s names a network in another form", o.ID)
		}
		out = append(out, p.Masked())
	}
	return out, nil
}

func (o Operator) secrets() (map[string]string, error) {
	out := map[string]string{}
	for name, path := range o.SecretFiles {
		data, err := readFile(path)
		if err != nil {
			return nil, fmt.Errorf("the operator %s: %w", o.ID, err)
		}
		out[name] = strings.TrimRight(string(data), "\r\n")
	}
	return out, nil
}

func (o Operator) pathSecret() (string, error) {
	if o.PathSecretFile == "" {
		return "", nil
	}
	data, err := readFile(o.PathSecretFile)
	return strings.TrimSpace(string(data)), err
}

func block(path, kind string) ([]byte, error) {
	data, err := readFile(path)
	if err != nil {
		return nil, err
	}
	b, rest := pem.Decode(data)
	if b == nil || b.Type != kind || len(bytes.TrimSpace(rest)) != 0 {
		return nil, fmt.Errorf("%s does not hold one %s in PEM", filepath.Base(path), strings.ToLower(kind))
	}
	return b.Bytes, nil
}

// key is the application's public key.
func (a Application) key() (*ecdh.PublicKey, error) {
	der, err := block(a.KeyFile, "PUBLIC KEY")
	if err != nil {
		return nil, err
	}
	parsed, err := x509.ParsePKIXPublicKey(der)
	if err != nil {
		return nil, fmt.Errorf("the application's key: %w", err)
	}
	switch k := parsed.(type) {
	case *ecdsa.PublicKey:
		return k.ECDH() //nolint:wrapcheck // it says that the curve is another
	case *ecdh.PublicKey:
		return k, nil
	}
	return nil, errors.New("the application's key is not on P-256")
}

func (s Statement) signer() (*sealed.Signer, error) {
	der, err := block(s.KeyFile, "PRIVATE KEY")
	if err != nil {
		return nil, err
	}
	defer clear(der)
	parsed, err := x509.ParsePKCS8PrivateKey(der)
	if err != nil {
		return nil, errors.New("the gateway's key is not in PKCS #8")
	}
	key, ok := parsed.(*ecdsa.PrivateKey)
	if !ok {
		return nil, errors.New("the gateway's key is not on P-256")
	}
	return sealed.NewSigner(key, s.KeyID, sealed.Naming{Type: s.Type, Issuer: s.Issuer, Audience: s.Audience, Members: s.Members}) //nolint:wrapcheck // named by the package
}

func (p Packs) keys() (map[string]ed25519.PublicKey, error) {
	out := map[string]ed25519.PublicKey{}
	for id, text := range p.Keys {
		raw, err := base64.StdEncoding.Strict().DecodeString(text)
		if err != nil || len(raw) != ed25519.PublicKeySize {
			return nil, fmt.Errorf("the platform's key %s is not an Ed25519 key in base64", id)
		}
		out[id] = raw
	}
	return out, nil
}
