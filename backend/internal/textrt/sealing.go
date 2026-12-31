// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// A session can come through a gateway that the institution runs itself and
// that takes a secret before it reaches this server (USSD-021, ADR-0146). The
// executor then says what is confirmed; the gateway writes the page, seals
// what is typed, and only the envelope arrives here.

// SealingHost is a Host of such a session.
type SealingHost interface {
	Host
	// Seals says whether the session came through a gateway that takes a
	// secret itself. The other methods are for such a session only.
	Seals() bool
	// OpenSecret gives the one-time values of the page of a content.
	OpenSecret(ctx context.Context, r SecretRequest) (SecretTicket, error)
	// VerifySealed has the institution check a secret that opens private
	// pages (USSD-020).
	VerifySealed(ctx context.Context, s SealedSecret) (Identity, error)
	// ApproveSealed has the institution check a secret together with the
	// content it confirms (USSD-027). The transaction's Summary is the content.
	ApproveSealed(ctx context.Context, t Transaction, s SealedSecret) (Approval, error)
}

// SecretRequest says what a secret confirms.
type SecretRequest struct {
	// DataSource and Operation are empty for a secret that only opens
	// private pages.
	DataSource, Operation string
	Content               []byte
	// OwnChallenge says that the application computes the challenge again
	// from the content, so that it cannot be a random one.
	OwnChallenge bool
}

// SecretTicket are the one-time values of one page.
type SecretTicket struct {
	Challenge [confirm.ChallengeSize]byte
	// ChallengeID names the challenge at the secure gateway; empty where it
	// has made none.
	ChallengeID string
	// Nonce and ID are the application's, or a random nonce of the role.
	Nonce, ID string
}

// SealedSecret is what the gateway sent, with what this server knows of the
// page it belongs to.
type SealedSecret struct {
	screen.Sealed

	Ticket         SecretTicket
	Content, Shown []byte
}

// viewAct is the act of a secret that only opens private pages.
const viewAct = "view"

// viewLifetime is how long such a page can be answered.
const viewLifetime = 5 * time.Minute

// secretState is a page of a secret that waits for the person. It holds no
// secret.
type secretState struct {
	Content   string   `json:"content"`
	Challenge []byte   `json:"challenge,omitempty"`
	ID        string   `json:"challengeId,omitempty"`
	Nonce     string   `json:"nonce,omitempty"`
	Party     string   `json:"id,omitempty"`
	Language  string   `json:"language,omitempty"`
	Release   string   `json:"release,omitempty"`
	Pages     []string `json:"pages,omitempty"`
	// Source, Operation and Own are those of the content's operation; empty
	// for private pages.
	Source    string `json:"source,omitempty"`
	Operation string `json:"operation,omitempty"`
	Own       bool   `json:"own,omitempty"`
	// Refused says why the last secret was not accepted. The person then
	// chooses to try again on an ordinary page, because the gateway's page
	// has no room for a reason and no other page may name a secret.
	Refused string `json:"refused,omitempty"`
}

// sealing is the host of a session whose secrets a gateway takes, or nil.
func (s *Session) sealing() SealingHost {
	if h, ok := s.host.(SealingHost); ok && h.Seals() {
		return h
	}
	return nil
}

func onlyInApp(why string) error {
	return stepError(kindPermission, plxerr.USSDApprovalInvalid, "a secret cannot be asked for through the institution's gateway: %s", why)
}

// viewContent is what a secret confirms that only opens private pages.
func (s *Session) viewContent() ([]byte, error) {
	c := confirm.Content{
		Act: viewAct, Rows: []confirm.Row{}, Ref: s.host.NewID(),
		Until: s.host.Now().UTC().Add(viewLifetime).Format("2006-01-02T15:04:05.000Z"),
	}
	raw, err := c.Canonical(s.contentLimits())
	if err != nil {
		return nil, onlyInApp(err.Error())
	}
	return raw, nil
}

func (s *Session) contentLimits() confirm.Limits {
	return confirm.Limits{Rows: int(s.rel.limits.Get(limits.ScaContentRows)), Bytes: int(s.rel.limits.Get(limits.ScaContentBytes))}
}

// openSecret writes the pages of a content as the gateway will, and has the
// host give their one-time values.
func (s *Session) openSecret(ctx context.Context, h SealingHost, r SecretRequest) (*secretState, error) {
	content, err := confirm.Parse(r.Content, s.contentLimits())
	if err != nil {
		return nil, onlyInApp(err.Error())
	}
	pack, err := s.rel.pack()
	if err != nil {
		return nil, onlyInApp(err.Error())
	}
	out := &secretState{Content: string(r.Content), Release: pack.Release, Source: r.DataSource, Operation: r.Operation, Own: r.OwnChallenge}
	err = onlyInApp("there is no language")
	for _, tag := range s.locale.chain {
		var words confirm.PageWords
		if words, err = pack.Page(content, tag); err != nil {
			continue
		}
		if out.Pages, err = confirm.Pages(content, words); err == nil {
			out.Language = tag
			break
		}
	}
	if err != nil {
		return nil, onlyInApp(err.Error())
	}
	t, err := h.OpenSecret(ctx, r)
	if err != nil {
		return nil, hostError("the page of the secret", err, plxerr.AuthDelegateFailed, kindCustom)
	}
	out.Challenge, out.ID, out.Nonce, out.Party = t.Challenge[:], t.ChallengeID, t.Nonce, t.ID
	return out, nil
}

// openView opens the page of a secret for private pages.
func (s *Session) openView(ctx context.Context, h SealingHost) (*secretState, error) {
	content, err := s.viewContent()
	if err != nil {
		return nil, err
	}
	return s.openSecret(ctx, h, SecretRequest{Content: content})
}

// sealed joins what the gateway sent to the page it answers.
func (p *secretState) sealed(from screen.Sealed) (SealedSecret, error) {
	shown, err := confirm.Shown{Release: p.Release, Language: p.Language, Lines: confirm.Hash(confirm.PageLines(p.Pages))}.Canonical()
	if err != nil || len(p.Challenge) != confirm.ChallengeSize {
		return SealedSecret{}, onlyInApp("the page is not one of this session")
	}
	return SealedSecret{
		Sealed: from, Content: []byte(p.Content), Shown: shown,
		Ticket: SecretTicket{Challenge: [confirm.ChallengeSize]byte(p.Challenge), ChallengeID: p.ID, Nonce: p.Nonce, ID: p.Party},
	}, nil
}

// lookAtSecret shows the page of a secret, or why the last one was refused.
func (s *Session) lookAtSecret(now *viewed, p *secretState) {
	out := &now.screen
	out.CanBack = true
	if p.Refused != "" {
		out.Error, out.Body = "", append(out.Body, blocks(screen.BlockText, p.Refused)...)
		out.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Choices: []screen.Choice{{Label: s.text(textAgain)}}}
		now.seen = seenHash("refused", p.Content)
		return
	}
	out.Prompt = &screen.Prompt{Kind: screen.PromptSecret}
	out.Secret = &screen.Secret{
		Content: p.Content, Language: p.Language, Release: p.Release, Challenge: confirm.Hash([confirm.ChallengeSize]byte(p.Challenge)),
		Nonce: p.Nonce, ID: p.Party, Pages: p.Pages,
	}
	now.seen = seenHash("secret", p.Nonce, p.Content)
}

// openAgain opens the page of a refused secret again: private pages with a new
// content, an operation with the same one.
func (s *Session) openAgain(ctx context.Context, p *secretState) (*secretState, error) {
	h := s.sealing()
	switch {
	case h == nil:
		return nil, onlyInApp("the session did not come through one")
	case p.Source == "":
		return s.openView(ctx, h)
	}
	return s.openSecret(ctx, h, SecretRequest{DataSource: p.Source, Operation: p.Operation, Content: []byte(p.Content), OwnChallenge: p.Own})
}

// answerSecret takes a person's reply to the page of a secret. It returns the
// sealed secret; nothing when the reply only asks for another try or cannot be
// used. A secret that arrives open is never taken: this server is not to
// have it.
func (s *Session) answerSecret(ctx context.Context, p *secretState, r screen.Reply) *screen.Sealed {
	switch {
	case p.Refused != "" && r.Kind == screen.ReplyChoice && r.Index == 0:
		next, err := s.openAgain(ctx, p)
		if err != nil {
			s.report(err)
			s.view.Error = s.text(textInApp)
			return nil
		}
		s.accept()
		*p = *next
	case p.Refused != "":
		s.view.Error = s.text(textChoose)
	case r.Kind == screen.ReplySecret && r.Sealed != nil:
		return r.Sealed
	default:
		s.view.Error = s.text(textRequired)
	}
	return nil
}

// refused keeps why a secret was not accepted.
func (s *Session) refused(p *secretState, err error) *secretState {
	return &secretState{
		Content: p.Content, Source: p.Source, Operation: p.Operation, Own: p.Own, Refused: s.text(textNotAccepted) + s.attemptsLeft(err),
	}
}

// giveSealed has the institution check a sealed secret before the option of a
// page runs.
func (s *Session) giveSealed(ctx context.Context, now *viewed, r screen.Reply) {
	h, p := s.sealing(), now.at.Secret
	if h == nil {
		now.at.PIN, now.at.Secret = "", nil
		return
	}
	got := s.answerSecret(ctx, p, r)
	if got == nil {
		return
	}
	sealed, err := p.sealed(*got)
	var id Identity
	if err == nil {
		id, err = h.VerifySealed(ctx, sealed)
	}
	if err != nil || !id.Authenticated {
		if err != nil {
			s.report(err)
		}
		now.at.Secret = s.refused(p, err)
		return
	}
	s.accept()
	now.at.PIN, now.at.Secret = "", nil
	s.setIdentity(id)
	now.pin.option.do(ctx)
}

// openPIN opens the page of the secret that an option has just asked for.
func (s *Session) openPIN(ctx context.Context, now *viewed) {
	h := s.sealing()
	if h == nil || now.at == nil || now.at.PIN == "" || now.at.Secret != nil {
		return
	}
	next, err := s.openView(ctx, h)
	if err != nil {
		s.report(err)
		now.at.PIN, s.view.Error = "", s.text(textInApp)
		return
	}
	now.at.Secret = next
}
