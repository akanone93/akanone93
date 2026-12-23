// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Input } from "@plux/ui";
import { type ReactElement, useEffect, useId, useRef, useState } from "react";
import "./commit-text.css";

/**
 * A text field that commits when it loses the focus or on Enter, and reverts on Escape: one undo step per change, and
 * a route rename that runs once (PC-14).
 */
export function CommitText(props: {
  readonly label: string;
  readonly value: string;
  readonly readOnly: boolean;
  readonly mono?: boolean;
  readonly list?: string;
  readonly error?: (text: string) => string | undefined;
  readonly onCommit: (text: string) => void;
}): ReactElement {
  const [text, setText] = useState(props.value);
  const editing = useRef(false);
  useEffect(() => {
    if (!editing.current) {
      setText(props.value);
    }
  }, [props.value]);
  const error = props.error?.(text);
  const errorId = useId();
  const commit = () => {
    editing.current = false;
    if (text !== props.value && error === undefined) {
      props.onCommit(text);
    } else if (error !== undefined) {
      setText(props.value);
    }
  };
  return (
    <div className="page-field" data-mono={props.mono === true || undefined}>
      <Input
        aria-label={props.label}
        value={text}
        readOnly={props.readOnly}
        list={props.list}
        aria-invalid={error === undefined ? undefined : true}
        aria-describedby={error === undefined ? undefined : errorId}
        onChange={(e) => {
          editing.current = true;
          setText(e.target.value);
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.currentTarget.blur();
          } else if (e.key === "Escape") {
            editing.current = false;
            setText(props.value);
          }
        }}
      />
      {error !== undefined && (
        <p id={errorId} className="page-field-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
