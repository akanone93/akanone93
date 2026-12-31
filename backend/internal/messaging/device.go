// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"slices"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// The claims of OpenID Connect that name a person's number.
const (
	claimNumber   = "phone_number"
	claimVerified = "phone_number_verified"
)

// keepOpened is how many plugin versions stay ready to be written from.
const keepOpened = 64

// Device is a device whose proof was checked.
type Device struct {
	Scope

	ID string
}

// DeviceMessage is what a device asks to send. It names a template of the
// version it runs and has no field for a text.
type DeviceMessage struct {
	Device Device

	Plugin   string
	Version  int64
	Template string
	// Params is a JSON object of the template's parameters.
	Params []byte
	// To is another recipient than the person; usually empty.
	To string
	// Locale is the language the device shows.
	Locale         string
	IdempotencyKey string
	// UserToken is the end user's token for this service.
	UserToken string
}

// SendFromDevice writes a template for a device and queues it, and returns
// the message's identifier. The person must be signed in with a verified
// number also when the message goes to somebody else, so that nobody sends
// without a name (CHN-027).
func (s *Service) SendFromDevice(ctx context.Context, m DeviceMessage) (string, error) {
	if s.o.Keys == nil || s.o.Claims == nil || s.o.Bundle == nil || s.o.Documents == nil {
		return "", unavailable("this server sends no messages for devices")
	}
	own, err := s.verifiedNumber(ctx, m)
	if err != nil {
		return "", err
	}
	if err := s.FromDevices(ctx, m.Device.Scope); err != nil {
		return "", err
	}
	from, err := s.templatesOf(ctx, m)
	if err != nil {
		return "", err
	}
	written, err := from.templates.Render(m.Template, m.Locale, m.Params, s.now())
	if err != nil {
		return "", err //nolint:wrapcheck // a Plux error without a value
	}
	to := own
	if m.To != "" {
		number, ok := phone.E164(m.To, "")
		if !ok {
			return "", invalid("the recipient is not a phone number in the form of E.164")
		}
		to = number
	}
	return s.Send(ctx, nil, Message{
		Scope: m.Device.Scope, Plugin: m.Plugin, Template: m.Template, Channel: ChannelApp, To: to, Own: to == own,
		Text: written.Text, Sensitive: written.Sensitive, IdempotencyKey: m.IdempotencyKey, Capabilities: from.capabilities,
		Actor: audit.Actor{Kind: "device", ID: m.Device.ID, Display: "device " + m.Device.ID},
	})
}

// verifiedNumber reads the number of the person from their token.
func (s *Service) verifiedNumber(ctx context.Context, m DeviceMessage) (string, error) {
	if m.UserToken == "" {
		return "", plxerr.New(plxerr.UserTokenInvalid, "sending an SMS needs the end user's token") //nolint:wrapcheck // a new Plux error
	}
	claims, err := s.o.Claims(ctx, m.Device, m.UserToken)
	if err != nil {
		return "", fmt.Errorf("messaging: verify the end user: %w", err)
	}
	number, _ := claims[claimNumber].(string)
	verified, _ := claims[claimVerified].(bool)
	canonical, ok := phone.E164(number, "")
	if !verified || !ok {
		return "", refused("the end user's token names no verified phone number")
	}
	return canonical, nil
}

// templatesKey names what templates were read from. The app's approvals are
// in its documents and not in its bundle, so the documents belong to it.
type templatesKey struct{ plugin, app, source, environment string }

// openedTemplates are the templates of a plugin version and what the plugin
// may send.
type openedTemplates struct {
	key          templatesKey
	templates    *textrt.Templates
	capabilities []schema.MessagingCapability
}

// version is a released version of a plugin with what reading it needs.
type version struct {
	key      templatesKey
	approved []schema.MessagingCapability
	limits   limits.Set
	// opened are its templates when they are still at hand.
	opened *openedTemplates
}

// versionOf finds the version of a plugin the device runs. It must be in a
// release the device's environment serves or was served.
func (s *Service) versionOf(ctx context.Context, tx pgx.Tx, m DeviceMessage) (version, error) {
	e, err := findPlace(ctx, tx, m.Device.App, m.Device.Environment)
	if err != nil {
		return version{}, err
	}
	device, err := storage.UUID(m.Device.ID)
	if err != nil {
		return version{}, fmt.Errorf("messaging: the device: %w", err)
	}
	row, err := dbgen.New(tx).FindSmsVersion(ctx, dbgen.FindSmsVersionParams{
		PluginKey: m.Plugin, PluginVersion: m.Version, AppID: e.app, EnvironmentID: e.environment, DeviceID: device,
	})
	if m.Plugin == "" || errors.Is(err, pgx.ErrNoRows) {
		return version{}, plxerr.New(plxerr.ResourceNotFound, "no release of this environment has the plugin in this version") //nolint:wrapcheck // a new Plux error
	}
	if err != nil {
		return version{}, fmt.Errorf("messaging: find the plugin version: %w", err)
	}
	v := version{key: templatesKey{plugin: string(row.PluginBundle), app: string(row.AppBundle), source: storage.ID(row.AppSource), environment: e.key}}
	if v.opened = s.cached(v.key); v.opened != nil {
		return v, nil
	}
	if v.limits, err = s.o.Limits(ctx, tx, m.Device.Scope); err != nil {
		return version{}, fmt.Errorf("messaging: read the limits: %w", err)
	}
	v.approved, err = s.approved(ctx, tx, m.Device.App, v.key.source)
	return v, err
}

// templatesOf reads the templates of the version the device runs.
func (s *Service) templatesOf(ctx context.Context, m DeviceMessage) (openedTemplates, error) {
	var v version
	err := s.inOrg(ctx, storage.Tenant{OrganizationID: m.Device.Organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		v, err = s.versionOf(ctx, tx, m)
		return err
	})
	if err != nil {
		return openedTemplates{}, err
	}
	if v.opened != nil {
		return *v.opened, nil
	}
	app, err := s.bundle(ctx, "", v.key.app)
	if err != nil {
		return openedTemplates{}, err
	}
	plugin, err := s.bundle(ctx, m.Plugin, v.key.plugin)
	if err != nil {
		return openedTemplates{}, err
	}
	// Only the templates are read, so what the pages of the plugin need of a
	// runtime does not matter here.
	templates, err := textrt.OpenTemplates(app, plugin, v.key.environment, textrt.Options{Limits: v.limits, Features: func(string) bool { return true }})
	if err != nil {
		return openedTemplates{}, fmt.Errorf("messaging: %w", err)
	}
	found := openedTemplates{key: v.key, templates: templates}
	for _, c := range templates.Messaging() {
		if capability := schema.MessagingCapability(c); slices.Contains(v.approved, capability) {
			found.capabilities = append(found.capabilities, capability)
		}
	}
	s.keep(found)
	return found, nil
}

// approved reads what the app's document approves for its plugins.
func (s *Service) approved(ctx context.Context, tx pgx.Tx, app, snapshot string) ([]schema.MessagingCapability, error) {
	fsys, err := s.o.Documents.SourceFiles(ctx, tx, app, []string{snapshot})
	if err != nil {
		return nil, fmt.Errorf("messaging: %w", err)
	}
	doc, err := document[schema.AppDocument](fsys, appFile)
	if err != nil {
		return nil, err
	}
	if doc.Capabilities == nil {
		return nil, nil
	}
	return doc.Capabilities.Messaging, nil
}

func (s *Service) bundle(ctx context.Context, key, hash string) (textrt.Bundle, error) {
	data, err := s.o.Bundle(ctx, []byte(hash))
	if err != nil {
		return textrt.Bundle{}, fmt.Errorf("messaging: read a bundle: %w", err)
	}
	if len(hash) != sha256.Size {
		return textrt.Bundle{}, errors.New("messaging: a stored bundle hash is not a SHA-256")
	}
	return textrt.Bundle{Key: key, Hash: [sha256.Size]byte([]byte(hash)), Data: data}, nil
}

// cached returns templates that were read before, or nil.
func (s *Service) cached(key templatesKey) *openedTemplates {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := slices.IndexFunc(s.opened, func(o openedTemplates) bool { return o.key == key })
	if i < 0 {
		return nil
	}
	found := s.opened[i]
	s.opened = append(slices.Delete(s.opened, i, i+1), found)
	return &found
}

func (s *Service) keep(o openedTemplates) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.opened) >= keepOpened {
		s.opened = slices.Delete(s.opened, 0, 1)
	}
	s.opened = append(s.opened, o)
}

// appFile is the app's document in the layout of the sources.
const appFile = "app.json"

// document decodes a source document.
func document[T any](fsys fs.FS, name string) (T, error) {
	var out T
	raw, err := fs.ReadFile(fsys, name)
	if err != nil {
		return out, fmt.Errorf("messaging: read %s: %w", name, err)
	}
	if err := json.Unmarshal(raw, &out); err != nil {
		return out, fmt.Errorf("messaging: decode %s: %w", name, err)
	}
	return out, nil
}
