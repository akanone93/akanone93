// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"errors"
	"fmt"
	"math/big"
	"regexp"
	"time"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// State is how far a short code has come (USSD-012).
type State string

// The states of a short code, in the order they are reached; a proven code
// becomes active or refused.
const (
	StateUnproven State = "unproven"
	StateProven   State = "proven"
	StateActive   State = "active"
	StateRefused  State = "refused"
)

// Proof is how the ownership of a short code was shown.
type Proof string

// The proofs of ownership.
const (
	// ProofDial is a dial of the one-time number through the code's adapter.
	ProofDial Proof = "dial"
	// ProofOperator is the operator's confirmation in writing.
	ProofOperator Proof = "operator"
)

// ShortCode is a registered short code.
type ShortCode struct {
	ID             string
	OrganizationID string
	Code           string
	Country        string
	// AdapterID is the connection that serves the code, or "".
	AdapterID    string
	State        State
	Proof        Proof
	Description  string
	DecisionNote string
	CreatedAt    time.Time
	ProvenAt     time.Time
	DecidedAt    time.Time
}

// Challenge is a proof that waits for its dial.
type Challenge struct {
	// Dial is what to dial, such as "*847*402913#". It holds the one-time
	// number, so it goes to the person who asked and nowhere else.
	Dial      string
	ExpiresAt time.Time
}

// The proof by dial. A number of six digits with five attempts in fifteen
// minutes is guessed once in 200,000 tries of the whole procedure.
const (
	proofDigits      = 6
	proofNumbers     = 1_000_000
	proofLifetime    = 15 * time.Minute
	maxProofAttempts = 5
)

// Bounds on the text of a short code; they keep a list readable and are not
// capacity limits.
const (
	maxDescription = 200
	maxReference   = 200
	maxNote        = 500
)

var (
	codeForm    = regexp.MustCompile(`^[0-9]{2,8}$`)
	countryForm = regexp.MustCompile(`^[A-Z]{2}$`)
)

// targetCode is the audit log's name for a short code.
const targetCode = "short_code"

// Register records a short code of the organisation. It opens nothing until
// it is proven and approved. It needs ussd.shortcodes.manage (USSD-012).
func (s *Service) Register(ctx context.Context, p auth.Principal, code, country, description string) (ShortCode, error) {
	if err := p.Authorize(auth.USSDShortCodesManage); err != nil {
		return ShortCode{}, fmt.Errorf("routing: %w", err)
	}
	if err := checkRegistration(code, country, description); err != nil {
		return ShortCode{}, err
	}
	var out ShortCode
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		if err := s.checkRoom(ctx, tx, p.OrganizationID); err != nil {
			return err
		}
		id, err := s.o.IDs.New()
		if err != nil {
			return fmt.Errorf("routing: %w", err)
		}
		row, err := dbgen.New(tx).InsertShortCode(ctx, dbgen.InsertShortCodeParams{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), Code: code, Country: country,
			Description: description, CreatedBy: p.Actor().Display, CreatedAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return registrationFailure(err)
		}
		out = shortCode(row)
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.ShortCodeRegistered, targetCode, id, name(row))
	})
	return out, err
}

// checkRegistration validates the form of a registration.
func checkRegistration(code, country, description string) error {
	if !codeForm.MatchString(code) {
		return plxerr.New(plxerr.InvalidFormat, "a short code is 2 to 8 digits, without its star and hash")
	}
	if !countryForm.MatchString(country) {
		return plxerr.New(plxerr.InvalidFormat, "the country is an ISO 3166-1 code of two capital letters")
	}
	return checkText("the description", description, maxDescription)
}

// checkText bounds a text a person wrote about a code.
func checkText(what, text string, most int) error {
	if !utf8.ValidString(text) {
		return plxerr.New(plxerr.InvalidFormat, "%s is not valid UTF-8", what)
	}
	if utf8.RuneCountInString(text) > most {
		return plxerr.New(plxerr.LimitExceeded, "%s is at most %d characters", what, most)
	}
	return nil
}

// checkRoom refuses a code beyond the number the organisation may register.
// A refused code counts until it is released, so the table stays bounded.
func (s *Service) checkRoom(ctx context.Context, tx pgx.Tx, organizationID string) error {
	set, err := s.limits(ctx, tx, organizationID)
	if err != nil {
		return err
	}
	q := dbgen.New(tx)
	if err := q.LockShortCodeOrganization(ctx, organizationID); err != nil {
		return fmt.Errorf("routing: lock the registrations: %w", err)
	}
	have, err := q.CountShortCodes(ctx)
	if err != nil {
		return fmt.Errorf("routing: count the short codes: %w", err)
	}
	if allowed := set.Get(limits.UssdShortCodesPerOrganization); have >= allowed {
		return plxerr.New(plxerr.LimitExceeded, "the organisation has %d short codes; ussd.shortCodesPerOrganization allows %d", have, allowed)
	}
	return nil
}

// registrationFailure turns the violation of the unique index into the
// caller's refusal. It does not say who holds the code.
func registrationFailure(err error) error {
	var pg *pgconn.PgError
	if errors.As(err, &pg) && pg.Code == "23505" {
		return plxerr.New(plxerr.ShortCodeConflict, "the short code is already registered in this country")
	}
	return fmt.Errorf("routing: store the short code: %w", err)
}

// List returns a page of the organisation's short codes in the order they
// were registered. It needs ussd.view.
func (s *Service) List(ctx context.Context, p auth.Principal, after storage.Cursor, size int32) ([]ShortCode, error) {
	if err := p.Authorize(auth.USSDView); err != nil {
		return nil, fmt.Errorf("routing: %w", err)
	}
	return s.list(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, after, size, false)
}

// ListAwaiting returns a page of the proven codes of every organisation,
// which wait for a decision. It is for an installation administrator
// (USSD-012).
func (s *Service) ListAwaiting(ctx context.Context, id auth.Identity, after storage.Cursor, size int32) ([]ShortCode, error) {
	if id.Kind != auth.KindUser || !id.InstallationAdmin {
		return nil, plxerr.New(plxerr.PermissionDenied, "only an installation administrator lists the short codes of every organisation")
	}
	return s.list(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, after, size, true)
}

// list reads a page of the codes a tenant sees.
func (s *Service) list(ctx context.Context, t storage.Tenant, after storage.Cursor, size int32, onlyProven bool) ([]ShortCode, error) {
	var out []ShortCode
	err := s.o.DB.InTx(ctx, t, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListShortCodes(ctx, dbgen.ListShortCodesParams{AfterID: after.AfterID(), OnlyProven: onlyProven, PageSize: size})
		if err != nil {
			return fmt.Errorf("routing: list the short codes: %w", err)
		}
		for _, r := range rows {
			out = append(out, shortCode(r))
		}
		return nil
	})
	return out, err //nolint:wrapcheck // wrapped above
}

// StartProof issues the one-time number that proves the code when it is
// dialled through the code's adapter. It replaces a proof that is pending. It
// needs ussd.shortcodes.manage (USSD-012).
func (s *Service) StartProof(ctx context.Context, p auth.Principal, id string) (Challenge, error) {
	if err := p.Authorize(auth.USSDShortCodesManage); err != nil {
		return Challenge{}, fmt.Errorf("routing: %w", err)
	}
	n, err := rand.Int(rand.Reader, big.NewInt(proofNumbers))
	if err != nil {
		return Challenge{}, fmt.Errorf("routing: draw a number: %w", err)
	}
	number := fmt.Sprintf("%0*d", proofDigits, n.Int64())
	var out Challenge
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		row, err := lockCode(ctx, tx, id)
		if err != nil {
			return err
		}
		if State(row.State) != StateUnproven {
			return alreadyProven(row)
		}
		now := s.now()
		out = Challenge{Dial: "*" + row.Code + "*" + number + "#", ExpiresAt: now.Add(proofLifetime)}
		hash := proofHash(number)
		if err := dbgen.New(tx).PutShortCodeProof(ctx, dbgen.PutShortCodeProofParams{
			ShortCodeID: row.ID, OrganizationID: row.OrganizationID, TokenHash: hash[:],
			ExpiresAt: storage.Timestamp(out.ExpiresAt), CreatedAt: storage.Timestamp(now),
		}); err != nil {
			return fmt.Errorf("routing: store the proof: %w", err)
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.ShortCodeProofStarted, targetCode, id, name(row))
	})
	if err != nil {
		return Challenge{}, err
	}
	return out, nil
}

// proofHash is what is stored of a one-time number.
func proofHash(number string) [sha256.Size]byte { return sha256.Sum256([]byte(number)) }

// Confirm records that the operator has confirmed the route in writing, in
// place of a dial. It is for an installation administrator (USSD-012).
func (s *Service) Confirm(ctx context.Context, id auth.Identity, codeID, reference string) (ShortCode, error) {
	if err := administrator(id); err != nil {
		return ShortCode{}, err
	}
	if reference == "" {
		return ShortCode{}, plxerr.New(plxerr.InvalidFormat, "the confirmation needs a reference, such as a contract number")
	}
	if err := checkText("the reference", reference, maxReference); err != nil {
		return ShortCode{}, err
	}
	return s.administer(ctx, codeID, func(ctx context.Context, tx pgx.Tx, row dbgen.ShortCode) (dbgen.ShortCode, error) {
		if State(row.State) != StateUnproven {
			return row, alreadyProven(row)
		}
		q := dbgen.New(tx)
		row, err := q.ProveShortCode(ctx, dbgen.ProveShortCodeParams{
			ID: row.ID, Proof: string(ProofOperator), Reference: reference, ProvenAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return row, fmt.Errorf("routing: store the confirmation: %w", err)
		}
		if err := q.DeleteShortCodeProof(ctx, row.ID); err != nil {
			return row, fmt.Errorf("routing: remove the pending proof: %w", err)
		}
		return row, s.audit(ctx, tx, storage.ID(row.OrganizationID), id.Actor(), audit.ShortCodeConfirmed, targetCode, codeID, name(row))
	})
}

// Decide approves or refuses a proven short code; a refusal needs a note. It
// is for an installation administrator (USSD-012).
func (s *Service) Decide(ctx context.Context, id auth.Identity, codeID string, approve bool, note string) (ShortCode, error) {
	if err := administrator(id); err != nil {
		return ShortCode{}, err
	}
	if !approve && note == "" {
		return ShortCode{}, plxerr.New(plxerr.InvalidFormat, "a refusal needs a note that says why")
	}
	if err := checkText("the note", note, maxNote); err != nil {
		return ShortCode{}, err
	}
	state, action := StateRefused, audit.ShortCodeRefused
	if approve {
		state, action = StateActive, audit.ShortCodeApproved
	}
	return s.administer(ctx, codeID, func(ctx context.Context, tx pgx.Tx, row dbgen.ShortCode) (dbgen.ShortCode, error) {
		switch State(row.State) {
		case StateProven:
		case StateUnproven:
			return row, plxerr.New(plxerr.OwnershipProofFailed, "the ownership of the short code is not proven yet")
		default:
			return row, plxerr.New(plxerr.RevisionConflict, "the short code is already %s; read it again", row.State)
		}
		row, err := dbgen.New(tx).DecideShortCode(ctx, dbgen.DecideShortCodeParams{
			ID: row.ID, State: string(state), Note: note, DecidedBy: id.Actor().Display, DecidedAt: storage.Timestamp(s.now()),
		})
		if err != nil {
			return row, fmt.Errorf("routing: store the decision: %w", err)
		}
		ids, err := environments(ctx, tx, row.ID)
		if err != nil {
			return row, err
		}
		if err := s.changed(ctx, tx, storage.ID(row.OrganizationID), ids...); err != nil {
			return row, err
		}
		// The dial that proves a code arrives without a person, in the ussd
		// role, which does not write the audit log; the decision records it.
		detail := fmt.Sprintf("%s, proven by %s at %s", name(row), *row.Proof, row.ProvenAt.Time.UTC().Format(time.RFC3339))
		return row, s.audit(ctx, tx, storage.ID(row.OrganizationID), id.Actor(), action, targetCode, codeID, detail)
	})
}

// administer runs a change an installation administrator makes to a code of
// any organisation. The organisation is not known until the code is read, so
// it reads under ScopeUSSD and then acts in that organisation only.
func (s *Service) administer(ctx context.Context, codeID string, f func(context.Context, pgx.Tx, dbgen.ShortCode) (dbgen.ShortCode, error)) (ShortCode, error) {
	uid, err := storage.UUID(codeID)
	if err != nil {
		return ShortCode{}, invalidID()
	}
	var out ShortCode
	err = s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		found, err := dbgen.New(tx).GetShortCode(ctx, uid)
		if err != nil {
			return readFailure(err)
		}
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: storage.ID(found.OrganizationID)}); err != nil {
			return fmt.Errorf("routing: %w", err)
		}
		row, err := lockCode(ctx, tx, codeID)
		if err != nil {
			return err
		}
		if row, err = f(ctx, tx, row); err != nil {
			return err
		}
		out = shortCode(row)
		return nil
	})
	if err != nil {
		return ShortCode{}, err //nolint:wrapcheck // wrapped above
	}
	return out, nil
}

// Release gives a short code up, with its routes and its pending proof. It
// needs ussd.shortcodes.manage.
func (s *Service) Release(ctx context.Context, p auth.Principal, id string) error {
	if err := p.Authorize(auth.USSDShortCodesManage); err != nil {
		return fmt.Errorf("routing: %w", err)
	}
	uid, err := storage.UUID(id)
	if err != nil {
		return invalidID()
	}
	// The transaction starts without the person, so that it sees every
	// environment the code routes to, also of apps barred to them.
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // wrapped below
		ids, err := environments(ctx, tx, uid)
		if err != nil {
			return err
		}
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}); err != nil {
			return fmt.Errorf("routing: %w", err)
		}
		row, err := dbgen.New(tx).DeleteShortCode(ctx, uid)
		if err != nil {
			return readFailure(err)
		}
		if err := s.changed(ctx, tx, p.OrganizationID, ids...); err != nil {
			return err
		}
		return s.audit(ctx, tx, p.OrganizationID, p.Actor(), audit.ShortCodeReleased, targetCode, id, name(row))
	})
}

// lockCode reads a code of the transaction's organisation for a change.
func lockCode(ctx context.Context, tx pgx.Tx, id string) (dbgen.ShortCode, error) {
	uid, err := storage.UUID(id)
	if err != nil {
		return dbgen.ShortCode{}, invalidID()
	}
	row, err := dbgen.New(tx).LockShortCode(ctx, uid)
	if err != nil {
		return dbgen.ShortCode{}, readFailure(err)
	}
	return row, nil
}

// readFailure tells a missing code from a failing database.
func readFailure(err error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return plxerr.New(plxerr.ResourceNotFound, "no such short code")
	}
	return fmt.Errorf("routing: read the short code: %w", err)
}

// invalidID refuses an identifier that is not one.
func invalidID() error {
	return plxerr.New(plxerr.InvalidFormat, "the short code identifier is not valid")
}

// alreadyProven refuses a second proof.
func alreadyProven(row dbgen.ShortCode) error {
	return plxerr.New(plxerr.RevisionConflict, "the short code is already %s; read it again", row.State)
}

// name is how the audit log calls a code.
func name(r dbgen.ShortCode) string { return r.Code + " in " + r.Country }

// ShortCodeOf converts a stored short code, for the service that changes its
// connection.
func ShortCodeOf(r dbgen.ShortCode) ShortCode { return shortCode(r) }

// shortCode converts a row.
func shortCode(r dbgen.ShortCode) ShortCode {
	out := ShortCode{
		ID: storage.ID(r.ID), OrganizationID: storage.ID(r.OrganizationID), Code: r.Code, Country: r.Country,
		AdapterID: storage.ID(r.AdapterID), State: State(r.State), Description: r.Description, DecisionNote: r.DecisionNote,
		CreatedAt: r.CreatedAt.Time, ProvenAt: r.ProvenAt.Time, DecidedAt: r.DecidedAt.Time,
	}
	if r.Proof != nil {
		out.Proof = Proof(*r.Proof)
	}
	return out
}
