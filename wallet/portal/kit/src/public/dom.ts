// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The parts of the pages without a sign-in: elements with text only, never markup, no session. */

/** Controls and signs that hide or turn the direction of a text; line ends stay. */
const HIDDEN = /(?!\n)[\p{Cc}\u061c\u200e\u200f\u2028\u2029\u202a-\u202e\u2066-\u2069]/gu;

/** A text of another party without control over its surroundings. */
export const tamed = (text: string): string => text.replace(HIDDEN, '⟨hidden⟩');

export type Child = Node | string | null;
type Name = keyof HTMLElementTagNameMap;

/** An element whose children are elements or plain text. */
export function el<K extends Name>(name: K, ...children: Child[]): HTMLElementTagNameMap[K] {
  const made = document.createElement(name);
  for (const child of children) if (child !== null) made.append(child);
  return made;
}

/** Text of a customer or a company, kept in its own direction. */
export const plain = (text: string): HTMLElement => el('bdi', tamed(text));

/** Names and values, one below the other; a value that is absent is left out. */
export function facts(rows: readonly (readonly [string, string | null])[]): HTMLDListElement {
  const list = el('dl');
  for (const [name, value] of rows) {
    if (value !== null) list.append(el('dt', name), el('dd', plain(value)));
  }
  return list;
}

export type Field = { label: string; input: HTMLInputElement; row: HTMLElement };

/** A field with its label. The browser is asked to keep and suggest nothing. */
export function field(label: string, type: 'text' | 'tel' | 'date' | 'search', most: number): Field {
  const input = el('input');
  input.type = type;
  input.maxLength = most;
  input.autocomplete = 'off';
  input.spellcheck = false;
  return { label, input, row: el('label', label, input) };
}

export function button(text: string, press: () => void): HTMLButtonElement {
  const made = el('button', text);
  made.type = 'button';
  made.addEventListener('click', press);
  return made;
}

/** A form that is never sent by the browser: the page takes what stands in it. */
export function form(submit: string, send: () => void, ...fields: Field[]): HTMLFormElement {
  const go = el('button', submit);
  go.type = 'submit';
  const made = el('form', ...fields.map((f) => f.row), go);
  made.addEventListener('submit', (event) => {
    event.preventDefault();
    send();
  });
  return made;
}

/** A place whose content is replaced and read out. */
export function region(): { node: HTMLElement; show: (...children: Child[]) => void } {
  const node = el('section');
  node.setAttribute('role', 'status');
  return {
    node,
    show: (...children) => node.replaceChildren(...children.filter((child) => child !== null)),
  };
}

/** A warning that stands above everything else. */
export function warning(text: string): HTMLElement {
  const made = el('p', el('strong', text));
  made.dataset.part = 'warning';
  return made;
}
