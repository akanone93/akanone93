// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ReactElement, ReactNode } from "react";

export interface TypeTagProps {
  readonly children: ReactNode;
}

/** A word about a row, such as its kind or a problem's code: mono, tertiary, in a column that a longer word widens (U10). */
export function TypeTag({ children }: TypeTagProps): ReactElement {
  return <span className="inline-block min-w-6 shrink-0 font-mono text-tag text-tertiary">{children}</span>;
}
