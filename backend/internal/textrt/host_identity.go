// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// detailAttempts is the detail of PINRejected that says how many attempts
// the institution leaves.
const detailAttempts = "attemptsLeft"

// pinQuestion is a question whose answer is the PIN, with the warning that
// it can be seen while it is typed (USSD-039).
func (s *Session) pinQuestion(kind questionKind, lines []string, data any) (actionResult, error) {
	q := &question{Kind: kind, Lines: lines, Notice: s.text(textPINVisible)}
	if kind == questionApproval {
		q.Title = s.say(textConfirm())
	}
	if data != nil {
		raw, err := json.Marshal(data)
		if err != nil {
			return actionResult{}, invalidInput("the question has no JSON form")
		}
		q.Data = raw
	}
	return actionResult{ask: q}, nil
}

// askAgain repeats a question after a PIN the institution did not accept.
func (s *Session) askAgain(q question, err error) (actionResult, error) {
	q.Error = s.pinRefused(err)
	return actionResult{ask: &q}, nil
}

// pinRefused tells the person that a PIN was not accepted and, when the
// institution refused it, how many attempts are left.
func (s *Session) pinRefused(err error) string {
	return s.text(textPINRefused) + s.attemptsLeft(err)
}

// attemptsLeft says how many attempts are left, or nothing.
func (s *Session) attemptsLeft(err error) string {
	var e *plxerr.Error
	if errors.As(err, &e) && e.Code == plxerr.PINRejected {
		// Only a number is taken from what the host said.
		if n, err := strconv.ParseUint(e.Details[detailAttempts], 10, 16); err == nil {
			return " " + s.say(textAttempts()) + " " + strconv.FormatUint(n, 10)
		}
	}
	return ""
}

func cancelledByPerson(what string) error {
	return stepError(kindCancelled, plxerr.ActionCancelled, "%s: the person went back", what)
}

// runBiometricAuth asks for the PIN in the place of the fingerprint
// (USSD-020).
func runBiometricAuth(ctx context.Context, c *actionCall) (actionResult, error) {
	reason, err := c.text("reason")
	if err != nil {
		return actionResult{}, err
	}
	if c.anySensitive() {
		return actionResult{}, invalidInput("biometricAuth: the reason shows a sensitive value")
	}
	if h := c.session.sealing(); h != nil {
		p, err := c.session.openView(ctx, h)
		if err != nil {
			return actionResult{}, err
		}
		return actionResult{ask: &question{Kind: questionPIN, Secret: p}}, nil
	}
	return c.session.pinQuestion(questionPIN, []string{reason}, nil)
}

// answerBiometricAuth has the institution check the PIN. Someone who goes
// back takes the branch `failure`, as on a device; a step without one fails
// as cancelled.
func answerBiometricAuth(ctx context.Context, c *actionCall, q question, a answer) (actionResult, error) {
	if a.cancelled {
		if c.wired("failure") {
			return actionResult{output: false, branch: "failure"}, nil
		}
		return actionResult{}, cancelledByPerson("biometricAuth")
	}
	id, err := c.session.verify(ctx, q, a)
	switch {
	case q.Secret != nil && (hasCode(err, plxerr.PINRejected) || err == nil && !id.Authenticated):
		q.Secret = c.session.refused(q.Secret, err)
		return actionResult{ask: &q}, nil
	case hasCode(err, plxerr.PINRejected), err == nil && !id.Authenticated:
		return c.session.askAgain(q, err)
	case err != nil:
		return actionResult{}, hostError("the PIN check", err, plxerr.AuthDelegateFailed, kindCustom)
	}
	c.session.setIdentity(id)
	return actionResult{output: true, branch: "success"}, nil
}

// verify has the institution check the secret of a question, sealed or not.
func (s *Session) verify(ctx context.Context, q question, a answer) (Identity, error) {
	if q.Secret == nil {
		return s.host.VerifyPIN(ctx, a.secret) //nolint:wrapcheck // named by the caller
	}
	h := s.sealing()
	if h == nil || a.sealed == nil {
		return Identity{}, onlyInApp("the session did not come through one")
	}
	sealed, err := q.Secret.sealed(*a.sealed)
	if err != nil {
		return Identity{}, err
	}
	return h.VerifySealed(ctx, sealed) //nolint:wrapcheck // named by the caller
}

func (c *actionCall) wired(branch string) bool {
	for _, b := range c.step.branches {
		if b.name == branch {
			return true
		}
	}
	return false
}

// pendingApproval is the Data of a questionApproval: what the person was
// shown is what is approved.
type pendingApproval struct {
	Source    string `json:"source"`
	Operation string `json:"operation"`
	Summary   []byte `json:"summary"`
}

// approvalKey says what an approval is good for: one call, of one operation,
// with exactly this summary.
type approvalKey struct{ plugin, source, operation, summary string }

// transactionSummary is what the person confirms (SEC-028).
type transactionSummary struct {
	Amount   string `json:"amount"`
	Currency string `json:"currency"`
	Payee    string `json:"payee"`
	Summary  string `json:"summary,omitempty"`
}

func (t transactionSummary) canonical() ([]byte, error) {
	data, err := json.Marshal(t)
	if err == nil {
		data, err = jcs.Canonicalize(data, 1)
	}
	if err != nil {
		return nil, invalidInput("the transaction has no canonical form")
	}
	return data, nil
}

// askApproval shows the transaction and asks for the PIN that confirms it
// (USSD-027).
func (o *operationCall) askApproval(t transactionSummary) (actionResult, error) {
	s := o.c.session
	if s.sealing() != nil {
		return actionResult{}, onlyInApp("the operation declares a transaction; a gateway confirms the general form only")
	}
	summary, err := t.canonical()
	if err != nil {
		return actionResult{}, err
	}
	lines := []string{s.say(textSum()) + " " + t.Amount + " " + t.Currency, s.say(textPayee()) + " " + t.Payee}
	if t.Summary != "" {
		lines = append(lines, t.Summary)
	}
	return s.pinQuestion(questionApproval, lines, pendingApproval{Source: o.spec.model.name, Operation: o.op.name, Summary: summary})
}

// approve has the institution check the PIN together with the summary the
// question showed. A second result is given when the person has to answer
// again.
func (o *operationCall) approve(ctx context.Context, q question, a answer) (Approval, []byte, *actionResult, error) {
	var p pendingApproval
	if err := decodeNumbers(q.Data, &p); err != nil || p.Source != o.spec.model.name || p.Operation != o.op.name {
		return Approval{}, nil, nil, stepError(kindPermission, plxerr.USSDApprovalInvalid, "the confirmed transaction is not that of the step")
	}
	out, err := o.c.session.host.Approve(ctx, Transaction{DataSource: p.Source, Operation: p.Operation, Summary: p.Summary}, a.secret)
	switch {
	case hasCode(err, plxerr.PINRejected):
		again, err := o.c.session.askAgain(q, err)
		return Approval{}, nil, &again, err
	case err != nil:
		o.c.session.noticeInApp(err)
		return Approval{}, nil, nil, hostError("the approval", err, plxerr.AuthDelegateFailed, kindCustom)
	case out.ChallengeID == "":
		return Approval{}, nil, nil, stepError(kindPermission, plxerr.USSDApprovalInvalid, "the approval names no challenge")
	}
	return out, p.Summary, nil, nil
}

func (o *operationCall) approvalKey(summary []byte) approvalKey {
	return approvalKey{plugin: o.spec.owner.key, source: o.spec.model.name, operation: o.op.name, summary: string(summary)}
}

// runSignTransaction shows amount and payee and asks for the PIN that
// confirms both (SEC-027).
func runSignTransaction(_ context.Context, c *actionCall) (actionResult, error) {
	o, err := transactionOf(c)
	if err != nil {
		return actionResult{}, err
	}
	if c.anySensitive() {
		return actionResult{}, invalidInput("signTransaction: a sensitive value cannot be shown to be confirmed")
	}
	payee, err := c.text("payee")
	if err != nil || strings.TrimSpace(payee) == "" {
		return actionResult{}, invalidInput("signTransaction: payee is not a text")
	}
	amount, currency, ok := amountOf(c.input["amount"])
	if !ok {
		return actionResult{}, invalidInput("signTransaction: amount is not an amount of money")
	}
	return o.askApproval(transactionSummary{Amount: amount, Currency: currency, Payee: payee})
}

// transactionOf finds the operation a signTransaction step names.
func transactionOf(c *actionCall) (*operationCall, error) {
	o, err := findOperation(c, "transaction")
	if err != nil {
		return nil, err
	}
	if o.mapping() == nil {
		return nil, stepError(kindPermission, plxerr.TransactionRequiresGateway, "signTransaction: %s.%s declares no transaction", o.spec.model.name, o.op.name)
	}
	return o, nil
}

func amountOf(v pxl.Value) (amount, currency string, ok bool) {
	switch x := v.(type) {
	case pxl.Money:
		amount, currency = x.Amount.String(), x.Currency
	case pxl.Map:
		currency, _ = x["currency"].(string)
		if s, isText := jsonOf(x["amount"]).(string); isText {
			amount = s
		}
	}
	return amount, currency, amount != "" && currency != ""
}

// answerSignTransaction keeps the approval for the apiCall that follows. Its
// output is a reference: the approval itself stays in the session.
func answerSignTransaction(ctx context.Context, c *actionCall, q question, a answer) (actionResult, error) {
	if a.cancelled {
		if c.wired("declined") {
			return actionResult{branch: "declined"}, nil
		}
		return actionResult{}, cancelledByPerson("signTransaction")
	}
	o, err := transactionOf(c)
	if err != nil {
		return actionResult{}, err
	}
	approval, summary, again, err := o.approve(ctx, q, a)
	if err != nil {
		return actionResult{}, err
	}
	if again != nil {
		return *again, nil
	}
	o.loader.approvals[o.approvalKey(summary)] = approval
	return actionResult{output: approval.ChallengeID, sensitive: true}, nil
}

// confirmed runs an operation that needs a confirmed transaction. An
// approval of signTransaction for the same summary is used, and used up;
// without one the person is asked now.
func (o *operationCall) confirmed(ctx context.Context) (actionResult, error) {
	t, err := o.summary()
	if err != nil {
		return actionResult{}, err
	}
	summary, err := t.canonical()
	if err != nil {
		return actionResult{}, err
	}
	key := o.approvalKey(summary)
	if approval, ok := o.loader.approvals[key]; ok {
		delete(o.loader.approvals, key)
		return o.call(ctx, &approval)
	}
	if o.c.anySensitive() {
		return actionResult{}, invalidInput("apiCall: a sensitive value cannot be shown to be confirmed")
	}
	return o.askApproval(t)
}

// answerAPICall sends the operation whose transaction the person has just
// confirmed.
func answerAPICall(ctx context.Context, c *actionCall, q question, a answer) (actionResult, error) {
	if a.cancelled {
		return actionResult{}, cancelledByPerson("apiCall")
	}
	o, err := operationOf(c)
	if err != nil {
		return actionResult{}, err
	}
	if o.confirmation() != nil {
		return o.answerContent(ctx, q, a)
	}
	if o.mapping() == nil {
		return actionResult{}, stepError(kindPermission, plxerr.USSDApprovalInvalid, "apiCall: the operation needs no confirmation")
	}
	approval, summary, again, err := o.approve(ctx, q, a)
	if err != nil {
		return actionResult{}, err
	}
	if again != nil {
		return *again, nil
	}
	// The request must still be the one that was shown.
	t, err := o.summary()
	if err != nil {
		return actionResult{}, err
	}
	if now, err := t.canonical(); err != nil || string(now) != string(summary) {
		return actionResult{}, errLinking("the request is not the one that was confirmed")
	}
	return o.call(ctx, &approval)
}

func errLinking(format string, args ...any) error {
	return stepError(kindPermission, plxerr.SCADynamicLinkingMismatch, format, args...)
}

// summary reads what is confirmed out of the request itself, at the places
// the source maps, so that nothing else can be sent than what is shown.
func (o *operationCall) summary() (transactionSummary, error) {
	m := o.mapping()
	var from any
	if o.spec.model.kind == fbs.DataSourceKindGraphql {
		from = jsonOf(o.input)
	} else {
		_, _, body, err := o.request(nil).body()
		if err != nil {
			return transactionSummary{}, err
		}
		from = jsonOf(body)
	}
	var out transactionSummary
	for _, f := range []struct {
		name, pointer string
		into          *string
	}{{"amount", m.amount, &out.Amount}, {"currency", m.currency, &out.Currency}, {"payee", m.payee, &out.Payee}, {"summary", m.summary, &out.Summary}} {
		if f.pointer == "" && f.name == "summary" {
			continue
		}
		v := pointerValue(from, f.pointer)
		if n, ok := v.(json.Number); ok && f.name == "amount" && !strings.ContainsAny(n.String(), ".eE") {
			v = n.String()
		}
		text, ok := v.(string)
		if !ok || text == "" {
			return out, errLinking("the %s of the transaction is not at its place in the request of %s.%s", f.name, o.spec.model.name, o.op.name)
		}
		*f.into = text
	}
	return out, nil
}

// pointerValue follows a JSON Pointer (RFC 6901), nil when it leads nowhere.
func pointerValue(v any, pointer string) any {
	if pointer == "" {
		return v
	}
	if !strings.HasPrefix(pointer, "/") {
		return nil
	}
	unescape := strings.NewReplacer("~1", "/", "~0", "~")
	for _, part := range strings.Split(pointer[1:], "/") {
		part = unescape.Replace(part)
		switch x := v.(type) {
		case map[string]any:
			v = x[part]
		case []any:
			i, err := strconv.Atoi(part)
			if err != nil || i < 0 || i >= len(x) || strconv.Itoa(i) != part {
				return nil
			}
			v = x[i]
		default:
			return nil
		}
	}
	return v
}

// runLogoutHost forgets the approvals no call has used: what a person has
// confirmed is not good for the next one.
func runLogoutHost(_ context.Context, c *actionCall) (actionResult, error) {
	l, err := loaderOf(c.session)
	if err != nil {
		return actionResult{}, err
	}
	clear(l.approvals)
	return actionResult{}, nil
}
