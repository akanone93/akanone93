// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// confirmationMapping is what a data source says of the content that a person
// confirms before an operation is sent (SEC-028).
type confirmationMapping struct {
	content, evidence string
	// ownChallenge says that the application computes the challenge again, and
	// byApplication that it checks the confirmation itself.
	ownChallenge, byApplication bool
	acts                        map[string]map[string]confirmationRow
}

// confirmationRow is a row an act may have.
type confirmationRow struct {
	kind  confirm.Type
	codes []string
}

func readConfirmation(c config) *confirmationMapping {
	out := &confirmationMapping{
		content: c.text("content"), evidence: c.text("evidence"), acts: map[string]map[string]confirmationRow{},
		ownChallenge: c.text("challenge") == "application", byApplication: c.text("verify") == "application",
	}
	acts, _ := c.object("acts")
	for name := range acts {
		act, _ := acts.object(name)
		rows, _ := act.object("rows")
		out.acts[name] = map[string]confirmationRow{}
		for key := range rows {
			row, _ := rows.object(key)
			codes, _ := row.object("codes")
			out.acts[name][key] = confirmationRow{kind: confirm.Type(row.text("type")), codes: slices.Sorted(maps.Keys(codes))}
		}
	}
	return out
}

// allows says whether the app has declared an act with these rows. Anything
// else has no words, and nobody has said that it may be confirmed (PLX-6072).
func (m *confirmationMapping) allows(c confirm.Content) bool {
	rows, ok := m.acts[c.Act]
	if !ok {
		return false
	}
	for _, r := range c.Rows {
		declared, ok := rows[r.Key]
		if !ok || declared.kind != r.Type || r.Code() != "" && !slices.Contains(declared.codes, r.Code()) {
			return false
		}
	}
	return true
}

// confirmation is what the person must confirm of the operation in the
// general form, or nil.
func (o *operationCall) confirmation() *confirmationMapping {
	if o.op.mutates(o.spec.model.kind) {
		return o.spec.confirmation
	}
	return nil
}

// content reads what is confirmed out of the request itself, so that nothing
// else can be sent than what is shown.
func (o *operationCall) content() (string, error) {
	m := o.confirmation()
	from, err := o.sent()
	if err != nil {
		return "", err
	}
	text, ok := pointerValue(from, m.content).(string)
	if !ok {
		return "", invalidInput("apiCall: the request holds no content to confirm at %s", m.content)
	}
	if m.evidence != "" && pointerValue(from, m.evidence) != nil {
		return "", invalidInput("apiCall: the place of the evidence, %s, already holds something", m.evidence)
	}
	return text, nil
}

// sent is the body of the request, or the variables of a mutation.
func (o *operationCall) sent() (any, error) {
	if o.spec.model.kind == fbs.DataSourceKindGraphql {
		return jsonOf(o.input), nil
	}
	_, _, body, err := o.request(nil).body()
	if err != nil {
		return nil, err
	}
	return jsonOf(body), nil
}

// askContent asks for the secret that confirms a content (USSD-027). Only the
// institution's own gateway can: it shows the content itself, so the
// institution knows what the person has read.
func (o *operationCall) askContent(ctx context.Context) (actionResult, error) {
	s, m := o.c.session, o.confirmation()
	h := s.sealing()
	if h == nil {
		return actionResult{}, onlyInApp("the session did not come through one")
	}
	if r := o.request(nil); r.auth && !s.authenticated {
		// Nobody types a secret for a request that cannot be sent.
		return actionResult{}, unauthorised(r)
	}
	if o.c.anySensitive() {
		return actionResult{}, invalidInput("apiCall: a sensitive value cannot be shown to be confirmed")
	}
	text, err := o.content()
	if err != nil {
		return actionResult{}, err
	}
	c, err := confirm.Parse([]byte(text), s.contentLimits())
	if err != nil || !m.allows(c) {
		return actionResult{}, stepError(kindPermission, plxerr.SCADynamicLinkingMismatch, "apiCall: the app does not declare the content that is to be confirmed")
	}
	p, err := s.openSecret(ctx, h, SecretRequest{
		DataSource: o.spec.model.name, Operation: o.op.name, Content: []byte(text), OwnChallenge: m.ownChallenge,
	})
	if err != nil {
		return actionResult{}, err
	}
	return actionResult{ask: &question{Kind: questionApproval, Secret: p}}, nil
}

// answerContent has the institution check the sealed secret together with the
// content, and sends the operation.
func (o *operationCall) answerContent(ctx context.Context, q question, a answer) (actionResult, error) {
	s, m := o.c.session, o.confirmation()
	h, p := s.sealing(), q.Secret
	if h == nil || p == nil || a.sealed == nil || p.Source != o.spec.model.name || p.Operation != o.op.name {
		return actionResult{}, stepError(kindPermission, plxerr.USSDApprovalInvalid, "the confirmed content is not that of the step")
	}
	sealed, err := p.sealed(*a.sealed)
	if err != nil {
		return actionResult{}, err
	}
	approval, err := h.ApproveSealed(ctx, Transaction{DataSource: p.Source, Operation: p.Operation, Summary: sealed.Content}, sealed)
	switch {
	case hasCode(err, plxerr.PINRejected):
		q.Secret = s.refused(p, err)
		return actionResult{ask: &q}, nil
	case err != nil:
		return actionResult{}, hostError("the approval", err, plxerr.AuthDelegateFailed, kindCustom)
	}
	// The request must still be the one that was shown.
	if now, err := o.content(); err != nil || now != p.Content {
		return actionResult{}, errLinking("the request is not the one that was confirmed")
	}
	if !m.byApplication {
		return o.call(ctx, &approval)
	}
	if o.input, err = o.withEvidence(sealed, approval); err != nil {
		return actionResult{}, err
	}
	return o.call(ctx, nil)
}

// withEvidence puts what the application checks into the request: the content,
// what was shown, the challenge, and its own approval of the secret in the
// place of a signature.
func (o *operationCall) withEvidence(s SealedSecret, a Approval) (pxl.Map, error) {
	var approval map[string]any
	if err := json.Unmarshal(a.Signature, &approval); err != nil {
		return nil, onlyInApp("the approval has no JSON form")
	}
	signed := pxl.Map{}
	for k, v := range approval {
		signed[k] = v
	}
	pointer := o.confirmation().evidence
	parent, name := pointer[:max(0, strings.LastIndexByte(pointer, '/'))], pointer[strings.LastIndexByte(pointer, '/')+1:]
	unescape := strings.NewReplacer("~1", "/", "~0", "~")
	out := maps.Clone(o.input)
	at := out
	for _, part := range strings.Split(parent, "/")[min(1, len(parent)):] {
		if part = unescape.Replace(part); part == "" {
			break
		}
		next, ok := at[part].(pxl.Map)
		if !ok {
			return nil, invalidInput("apiCall: the request has no place for the evidence at %s", pointer)
		}
		next = maps.Clone(next)
		at[part], at = next, next
	}
	at[unescape.Replace(name)] = pxl.Map{
		"content": string(s.Content), "shown": string(s.Shown),
		"challenge": base64.RawURLEncoding.EncodeToString(s.Ticket.Challenge[:]), "approval": signed,
	}
	return out, nil
}
