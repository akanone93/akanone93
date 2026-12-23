// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { widget } from "@plux/schema";
import { designScopes, formKey } from "../plugin-canvas/design-scope.ts";
import {
  addFieldRecipe,
  addFormRecipe,
  addValidatorRecipe,
  bindFieldRecipe,
  boundField,
  FIELD_TYPES,
  formState,
  formsOf,
  INPUT_TYPES,
  ibanValid,
  removeValidatorRecipe,
  sampleValue,
  setFieldTypeRecipe,
  setValidatorRecipe,
  type ValidatorTexts,
  validateField,
} from "./forms-model.ts";

const t: ValidatorTexts = {
  required: "Required",
  length: (a, b) => `len ${a}-${b}`,
  range: (a, b) => `range ${a}-${b}`,
  invalid: "Invalid",
  email: "Email",
  phone: "Phone",
  iban: "IBAN",
};
const page = {
  kind: "page",
  id: "p",
  forms: [
    {
      id: "f",
      name: "signup",
      fields: [
        {
          name: "name",
          type: "string",
          initial: "",
          validators: [
            { kind: "required", message: "Enter your name" },
            { kind: "length", min: 2, max: 20 },
          ],
        },
        { name: "email", type: "string", initial: "ada@", validators: [{ kind: "email" }] },
        { name: "age", type: "int?", initial: 12, validators: [{ kind: "range", min: 18, max: 130 }] },
        { name: "iban", type: "string", validators: [{ kind: "iban" }] },
      ],
    },
  ],
};

describe("PC-26 forms at design time [STA-020]", () => {
  test("built-in checks give their declared message, else the built-in one; valid values pass", () => {
    const [form] = formsOf(page);
    const [name, email, age, iban] = form?.fields ?? [];
    expect(name && validateField(name, "", t)).toBe("Enter your name");
    expect(name && validateField(name, "A", t)).toBe("len 2-20");
    expect(email && validateField(email, "ada@", t)).toBe("Email");
    expect(age && validateField(age, 12, t)).toBe("range 18-130");
    expect(ibanValid("GB82 WEST 1234 5698 7654 32")).toBe(true);
    expect(ibanValid("GB82WEST12345698765431")).toBe(false);
    for (const f of form?.fields ?? []) {
      expect(validateField(f, sampleValue(f), t)).toBeUndefined();
    }
    expect(iban && sampleValue(iban)).toBe("GB82WEST12345698765432");
  });

  test("a form's state per preview mode lands in the page scope under its name", () => {
    const [form] = formsOf(page);
    if (form === undefined) {
      throw new Error("no form");
    }
    expect(formState(form, "pristine", t)).toMatchObject({
      errors: {},
      status: "idle",
      valid: true,
      touched: { name: false },
    });
    expect(formState(form, "errors", t)).toMatchObject({
      errors: { name: "Enter your name", email: "Email", age: "range 18-130" },
      valid: false,
    });
    expect(formState(form, "submitting", t)).toMatchObject({
      status: "submitting",
      values: { email: "ada@example.com" },
    });
    const doc = { kind: "page", content: new Uint8Array(), parsed: page };
    const scope = designScopes([doc], { modes: new Map([[formKey("p", "signup"), "errors"]]), text: t }).get("p");
    expect(scope?.page["signup"]).toMatchObject({ errors: { name: "Enter your name" } });
  });

  test("forms, fields and checks are edited in the page; an input binds to a field in one step", () => {
    const draft: Record<string, unknown> = { kind: "page" };
    addFormRecipe("id1", "login")(draft);
    addFieldRecipe(0, "password")(draft);
    addValidatorRecipe(0, 1, "length")(draft);
    setValidatorRecipe(0, 1, 0, "min", 8)(draft);
    expect(formsOf(draft)[0]?.fields[1]?.validators).toEqual([{ kind: "length", min: 8, max: 100 }]);
    removeValidatorRecipe(0, 1, 0)(draft);
    expect(formsOf(draft)[0]?.fields[1]?.validators).toEqual([]);
    const root = {
      id: "r",
      type: "Column",
      children: [{ id: "tf", type: "TextField", props: { decoration: { labelText: "Name" } } }],
    };
    bindFieldRecipe("tf", "signup", "name")({ root });
    const tf = root.children[0] as Record<string, unknown>;
    expect(tf["props"]).toEqual({
      value: { $expr: "page.signup.values.name" },
      decoration: { labelText: "Name", errorText: { $expr: "page.signup.errors.name" } },
    });
    expect(JSON.stringify(tf["events"])).toContain("page.signup.touched.name");
    expect(boundField(tf)).toEqual({ form: "signup", field: "name" });
  });

  test("every input binds with its own property and event [STU-065]", () => {
    const bind = (type: string): Record<string, unknown> => {
      const root: Record<string, unknown> = { id: "in", type };
      bindFieldRecipe("in", "signup", "x")({ root });
      expect(boundField(root)).toEqual({ form: "signup", field: "x" });
      return root;
    };
    const write = (value: string) => ({
      steps: [{ id: "write", action: "setState", input: { path: "page.signup.values.x", value: { $expr: value } } }],
    });
    const read = { $expr: "page.signup.values.x" };
    expect(FIELD_TYPES).toContain("money?");
    for (const type of ["PhoneInput", "IbanInput", "AmountInput", "SecureTextField", "SwitchListTile"]) {
      expect(bind(type)).toEqual({ id: "in", type, props: { value: read }, events: { onChanged: write("event") } });
    }
    for (const type of ["Radio", "RadioListTile"]) {
      const node = bind(type);
      expect(node["props"]).toEqual({ groupValue: read });
      expect(node["events"]).toEqual({ onChanged: write('event ?? ""') });
    }
    for (const type of ["Checkbox", "CheckboxListTile"]) {
      expect(bind(type)["events"]).toEqual({ onChanged: write("event ?? false") });
    }
    for (const type of ["CountryPicker", "CurrencyPicker"]) {
      expect(bind(type)).toEqual({ id: "in", type, props: { value: read }, events: { onSelected: write("event") } });
    }
  });

  test("a field a secure text field writes is sensitive (E-A-L15) [SCH-012] [SEC-092]", () => {
    const bound = (type: string, field: string) => {
      const draft = structuredClone({ ...page, root: { id: "in", type } }) as Record<string, unknown>;
      const before = structuredClone(draft["forms"]);
      bindFieldRecipe("in", "signup", field)(draft);
      expect(boundField(draft["root"] as Record<string, unknown>)).toEqual({ form: "signup", field });
      const marked = formsOf(draft)[0]?.fields.filter((f) => f.sensitive === true);
      return { before, after: draft["forms"], marked: marked?.map((f) => f.name) };
    };
    expect(bound("SecureTextField", "name").marked).toEqual(["name"]);
    const plain = bound("TextField", "name");
    expect(plain.after).toEqual(plain.before);
  });

  test("a field takes the mark of the registry's event that writes it (E-A-f5-01) [SCH-012] [SEC-092]", () => {
    // The secure text field's registry entry says so in words only.
    const inWords = ["SecureTextField"];
    const marked = Object.keys(INPUT_TYPES).filter((type) => {
      const draft = {
        root: { id: "in", type },
        forms: [{ id: "f", name: "g", fields: [{ name: "x", type: "string" }] }],
      };
      bindFieldRecipe("in", "g", "x")(draft);
      return formsOf(draft)[0]?.fields[0]?.sensitive === true;
    });
    const declared = Object.entries(INPUT_TYPES)
      .filter(([type, b]) => widget(type)?.events?.find((e) => e.name === b.event)?.sensitive === true)
      .map(([type]) => type);
    expect(declared).toContain("IbanInput");
    expect(marked.sort()).toEqual([...declared, ...inWords].sort());
  });

  test("a sensitive field stays so, whatever input it is bound to (E-A-L15) [SCH-012]", () => {
    for (const type of ["SecureTextField", "TextField"]) {
      const forms = [{ id: "f", name: "signup", fields: [{ name: "pin", type: "string", sensitive: true }] }];
      const draft = { root: { id: "in", type }, forms: structuredClone(forms) };
      bindFieldRecipe("in", "signup", "pin")(draft);
      expect([type, draft.forms]).toEqual([type, forms]);
    }
  });

  test("a new type takes an initial value that fits it [STA-020]", () => {
    const page = { forms: [{ id: "f", name: "signup", fields: [{ name: "x", type: "string", initial: "" }] }] };
    const retype = (type: string) => {
      setFieldTypeRecipe(0, 0, type)(page as unknown as Record<string, unknown>);
      return (page.forms[0] as (typeof page.forms)[number]).fields[0];
    };
    expect(retype("date?")).toEqual({ name: "x", type: "date?" } as never);
    expect(retype("bool")).toEqual({ name: "x", type: "bool", initial: false } as never);
    expect(retype("string")).toEqual({ name: "x", type: "string", initial: "" });
  });
});
