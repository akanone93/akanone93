// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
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
	valid, err := ref.validate(ctx)
	if err != nil {
		return actionResult{}, err
	}
	branch := "invalid"
	if valid {
		branch = "valid"
	}
	return actionResult{output: valid, branch: branch}, nil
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
	valid, err := ref.validate(ctx)
	if err != nil {
		return actionResult{}, err
	}
	if !valid {
		for _, b := range c.step.branches {
			if b.name == "invalid" {
				return actionResult{branch: b.name}, nil
			}
		}
		return actionResult{}, fail(plxerr.FormInvalid, "form %s is invalid: %s", ref.form.name, strings.Join(ref.invalid(), ", "))
	}
	ref.scope.setForm(ref.form, pxl.Map{formStatus: formSubmitting})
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

// validate marks every field as touched, so that its error shows, and judges
// the form with the validators that are graphs too.
func (ref formRef) validate(ctx context.Context) (bool, error) {
	at, err := stepOf(ctx)
	if err != nil {
		return false, err
	}
	touched := pxl.Map{}
	for _, x := range ref.form.fields {
		touched[x.name] = true
	}
	ref.scope.setForm(ref.form, pxl.Map{formTouched: touched})
	errs := ref.scope.formPart(ref.form, formErrors)
	if errs == nil {
		errs = pxl.Map{}
	}
	valid := ref.state()[formValid] == true
	refused := false
	for _, x := range ref.form.fields {
		if errs[x.name] != nil {
			continue
		}
		if message := at.runner.ask(ctx, at.run, ref, x); message != "" {
			errs[x.name], refused = message, true
		}
	}
	if refused {
		// What a graph says is not known to the session's validators, so it is
		// put in without judging the form again.
		next := pxl.Map{}
		for k, v := range ref.state() {
			next[k] = v
		}
		next[formErrors], next[formValid] = errs, false
		ref.scope.set(ref.form.name, next)
	}
	return valid && !refused, nil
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
	ref.scope.setForm(ref.form, pxl.Map{formStatus: status})
}

// ask runs the validators of a field that are graphs, and gives the first
// message. One that fails refuses the field: nothing unchecked is submitted.
func (r *graphRunner) ask(ctx context.Context, x *run, ref formRef, field *fieldModel) string {
	value := ref.scope.formPart(ref.form, formValues)[field.name]
	if value == nil || value == "" {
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
			return r.refusal(ref, v, textUnchecked)
		case text != "":
			return text
		case end.value == false:
			return r.refusal(ref, v, textInvalid)
		}
	}
	return ""
}

// refusal is the message of a validator, or the runtime's own.
func (r *graphRunner) refusal(ref formRef, v *validatorModel, own ownText) string {
	if v.translated != nil {
		if text, err := eval(v.translated, ref.scope.view()); err == nil {
			if s, ok := text.(string); ok && s != "" {
				return s
			}
		}
	}
	if v.message != "" {
		return v.message
	}
	return r.session.ownText(own)
}
