// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { IconName } from "@plux/ui";
import type { ReactElement, ReactNode } from "react";
import { FoldCard } from "../panels/fold.tsx";
import { useSource } from "./source-context.tsx";
import { type Path, pointerOf, problemsAt } from "./source-model.ts";

/**
 * A folding section of the form. Its head says how much is filled in, or how many problems are inside: a closed
 * section never hides one.
 */
export function SourceFold(p: {
  readonly id: string;
  readonly icon: IconName;
  readonly title: string;
  /** The values whose problems this section shows. */
  readonly under: readonly Path[];
  readonly set: number;
  readonly children: ReactNode;
}): ReactElement {
  const { problems, at, m } = useSource();
  const found = p.under.flatMap((path) => problemsAt(problems, pointerOf([...at, ...path]), true)).length;
  const note = found > 0 ? m.sectionProblems(found) : p.set > 0 ? m.sectionSet(p.set) : undefined;
  return (
    <FoldCard id={p.id} icon={p.icon} title={p.title} label={p.title} bodyClassName="source-fold" note={note}>
      {p.children}
    </FoldCard>
  );
}
