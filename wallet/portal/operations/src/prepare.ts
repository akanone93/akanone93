// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * An action that two persons sign (operations §17): the page prepares it with the complete request as its
 * content, each of them signs its change, and the second one lets it be carried out.
 */
import { formOf } from './statement';
import type { Record_ } from './wire';

const utf8 = new TextEncoder();
const last = (value: unknown): string => String(value ?? '').toLowerCase();

/** The word for the direction of an operation that has more than one, from what the request asks for. */
const DIRECTIONS: Readonly<Record<string, (request: Record_) => string>> = {
  'party.SetStatus': (r) =>
    last(r.state).endsWith('_restricted') ? 'restrict' : last(r.state).endsWith('_deceased') ? 'death' : 'release',
  'config.SetFeature': (r) => (r.on === true ? 'on' : 'off'),
  'risk.DecideCase': (r) =>
    last(r.result).endsWith('_match') ? 'screening' : last(r.result).endsWith('_reject') ? 'reject' : 'release',
  'agent.SetAgentStatus': (r) => (last(r.action).endsWith('_suspend') ? 'suspend' : 'lift'),
  'agent.SetOutletStatus': (r) => (last(r.action).endsWith('_suspend') ? 'suspend' : 'lift'),
  'agent.Terminate': () => 'lift',
  'merchant.SetStatus': (r) => (/_(restricted|suspended)$/.test(last(r.status)) ? 'restrict' : 'lift'),
};

export function actionOf(op: string, request: Record_): string {
  const direction = DIRECTIONS[op]?.(request);
  return direction ? `${op}:${direction}` : op;
}

const ENTITY = /^[a-z]{3}_[0-9a-z]{26}$/;

/** The request of `ops.PrepareAction` without its key; null where the content or its record is missing. */
export function prepared(op: string, request: Record_, reason: string, viewId?: string): Record_ | null {
  const content = formOf(request);
  const subject = Object.values(request).find((value) => typeof value === 'string' && ENTITY.test(value));
  if (content === null || typeof subject !== 'string') return null;
  return {
    ...(viewId ? { viewId } : {}),
    action: actionOf(op, request),
    subjectId: subject,
    reason,
    content: btoa(String.fromCharCode(...utf8.encode(content))),
  };
}

const isText = (value: unknown): value is string => typeof value === 'string' && value !== '';

/** The reason that a request names itself. */
export const reasonOf = (request: Record_): string | null => [request.reasonCode, request.reason].find(isText) ?? null;
