// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"maps"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// The states of a submission (STA-020).
const (
	formSubmitting = "submitting"
	formSucceeded  = "succeeded"
	formFailed     = "failed"
)

// formOf finds the form a step names, in the component first.
func formOf(c *actionCall) (formRef, error) {
	name, ok := c.input["form"].(string)
	if !ok {
		return formRef{}, fail(plxerr.ActionValueInvalid, "%s: form is not a form name", c.action.Name)
	}
	for _, s := range []*scopeState{c.env.component, c.env.page} {
		if s == nil {
			continue
		}
		if f := s.form(name); f != nil {
			return formRef{scope: s, form: f}, nil
		}
	}
	return formRef{}, fail(plxerr.FormNotInScope, "%s: no form %s is in scope where this run started", c.action.Name, name)
}

func runValidateForm(ctx context.Context, c *actionCall) (actionResult, error) {
	ref, err := formOf(c)
	if err != nil {
		return actionResult{}, err
	}
	invalid, err := ref.validate(ctx, c.session)
	if err != nil {
		return actionResult{}, err
	}
	if len(invalid) > 0 {
		return actionResult{output: false, branch: "invalid"}, nil
	}
	return actionResult{output: true, branch: "valid"}, nil
}

// runSubmitForm gives the values of a valid form. An invalid one takes the
// branch `invalid` when the step has it, and fails the step otherwise.
func runSubmitForm(ctx context.Context, c *actionCall) (actionResult, error) {
	ref, err := formOf(c)
	if err != nil {
		return actionResult{}, err
	}
	at, err := stepOf(ctx)
	if err != nil {
		return actionResult{}, err
	}
	invalid, err := ref.validate(ctx, c.session)
	if err != nil {
		return actionResult{}, err
	}
	if len(invalid) > 0 {
		// A device leaves the status of the last submission. Here the screen
		// after a secret reads it, so it must not say that this one went well.
		ref.put(pxl.Map{formStatus: formFailed})
		for _, b := range c.step.branches {
			if b.name == "invalid" {
				return actionResult{branch: b.name}, nil
			}
		}
		return actionResult{}, fail(plxerr.FormInvalid, "form %s is invalid: %s", ref.form.name, strings.Join(invalid, ", "))
	}
	ref.put(pxl.Map{formStatus: formSubmitting})
	at.run.forms = append(at.run.forms, ref)
	return actionResult{
		output:    ref.scope.formPart(ref.form, formValues),
		sensitive: ref.scope.sensitivePath([]string{ref.form.name, formValues}),
	}, nil
}

func runResetForm(_ context.Context, c *actionCall) (actionResult, error) {
	ref, err := formOf(c)
	if err != nil {
		return actionResult{}, err
	}
	for _, x := range ref.form.fields {
		delete(ref.scope.derived, ref.form.name+"."+x.name)
	}
	ref.scope.set(ref.form.name, ref.scope.newForm(ref.form))
	return actionResult{}, nil
}

// validate judges the form with every field touched, so that its errors
// show, then asks the validators that are graphs about the fields that passed
// (STA-021). It names the invalid fields.
func (ref formRef) validate(ctx context.Context, s *Session) ([]string, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return nil, err
	}
	invalid := s.submitErrors(ref.scope, ref.form)
	errs := ref.scope.formPart(ref.form, formErrors)
	refused := false
	for _, x := range ref.form.fields {
		if slices.Contains(invalid, x.name) {
			continue
		}
		if message := at.runner.ask(ctx, at.run, ref, x); message != "" {
			errs[x.name], refused = message, true
		}
	}
	if !refused {
		return invalid, nil
	}
	ref.put(pxl.Map{formErrors: errs, formValid: false})
	return ref.invalid(), nil
}

// put replaces parts of the form's state without judging it again: only the
// runner knows what a validator that is a graph has said.
func (ref formRef) put(parts pxl.Map) {
	next := maps.Clone(ref.state())
	maps.Copy(next, parts)
	ref.scope.set(ref.form.name, next)
}

func (ref formRef) state() pxl.Map {
	out, _ := ref.scope.values[ref.form.name].(pxl.Map)
	return out
}

// invalid names the fields with an error.
func (ref formRef) invalid() []string {
	var out []string
	errs := ref.scope.formPart(ref.form, formErrors)
	for _, x := range ref.form.fields {
		if errs[x.name] != nil {
			out = append(out, x.name)
		}
	}
	return out
}

// ended says how the run that submitted the form ended.
func (ref formRef) ended(succeeded bool) {
	if ref.state()[formStatus] != formSubmitting {
		return
	}
	status := formFailed
	if succeeded {
		status = formSucceeded
	}
	ref.put(pxl.Map{formStatus: status})
}

// ask runs the validators of a field that are graphs, and gives the first
// message. One that fails refuses the field: nothing unchecked is submitted.
func (r *graphRunner) ask(ctx context.Context, x *run, ref formRef, field *fieldModel) string {
	value := ref.scope.formPart(ref.form, formValues)[field.name]
	if absent(value) {
		return "" // An empty field is a matter of the rule `required`.
	}
	for _, v := range field.validators {
		if v.graph == nil {
			continue
		}
		end := r.alone(ctx, modeCheck, pending{
			handler: &handlerModel{graph: v.graph}, env: ref.scope.view(), page: x.page, event: value,
			sensitive: ref.scope.sensitivePath([]string{ref.form.name, formValues, field.name}), trigger: triggerValidator,
		})
		text, _ := end.value.(string)
		switch {
		case end.kind != endDone && end.kind != endStopped:
			r.session.report(plxerr.New(plxerr.FormAsyncValidatorFailed, "the validator of %s.%s failed", ref.form.name, field.name))
			return r.session.failureText(ref.scope.view(), v, failure{key: "unchecked"})
		case text != "":
			return text
		case end.value == false:
			return r.session.failureText(ref.scope.view(), v, failure{key: "invalid"})
		}
	}
	return ""
}
