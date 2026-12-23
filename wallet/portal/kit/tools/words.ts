// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Fails when a state of a module file has no word in states.ts, or a word belongs to no state. */
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const PORTAL = resolve(import.meta.dir, '../..');
const MODULES = join(PORTAL, '../docs/modules');

/** Entity of states.ts: the module file and its section. */
const PLACE: Record<string, string> = {
  movement: 'movement',
  verdict: 'watch',
  ledger_account: 'ledger 3.1',
  hold: 'ledger 3.2',
  business_day: 'ledger 3.3',
  wallet: 'wallets 3.1',
  restriction: 'wallets 3.2',
  unclaimed: 'wallets 3.3',
  estate: 'wallets 3.4',
  item: 'operations 3.1',
  adjustment: 'operations 3.3',
  export: 'operations 3.4',
  batch: 'settlement 3.1',
  statement: 'settlement 3.2',
  exception: 'settlement 3.3',
  position: 'settlement 3.4',
  party: 'parties 3.1',
  relation: 'parties 3.2',
  contact: 'parties 3.3',
  document: 'parties 3.4',
  phone_change: 'parties 3.5',
  number_claim: 'parties 3.6',
  duplicate: 'parties 3.7',
  application: 'onboarding 3.1',
  verification: 'onboarding 3.2',
  closure: 'onboarding 3.3',
  access: 'identity 3.1',
  phone: 'identity 3.2',
  session: 'identity 3.4',
  approval: 'identity 3.5',
  recovery: 'identity 3.7',
  emergency_stop: 'trust 3.1',
  fraud_report: 'trust 3.3',
  consent: 'consent 3.1',
  privacy_request: 'consent 3.2',
  legal_hold: 'consent 3.3',
  data_incident: 'consent 3.5',
  card: 'cards 3.1',
  authorisation: 'cards 3.2',
  loan_application: 'lending 3.1',
  loan: 'lending 3.2',
  goal: 'savings 3.1',
  deposit: 'savings 3.3',
  group: 'savings 3.4',
  policy: 'savings 3.7',
  claim: 'savings 3.8',
  biller: 'payments 3.1',
  token: 'payments 3.3',
  schedule: 'transfers 3.2',
  remittance: 'transfers 3.5',
  recall: 'transfers 3.6',
  agent: 'agents 3.1',
  outlet: 'agents 3.2',
  hand_over: 'agents 3.3',
  merchant: 'merchants 3.1',
  dispute_notice: 'merchants 3.4',
  partner: 'marketplace 3.1',
  mini_app: 'marketplace 3.2',
  offer: 'marketplace 3.5',
  company: 'business 3.1',
  company_user: 'business 3.2',
  order: 'business 3.3',
  payment_file: 'business 3.4',
  supplier: 'business 3.5',
  invoice: 'business 3.6',
  collection: 'business 3.7',
  case: 'risk 3.2',
  screening: 'risk 3.3',
  list_entry: 'risk 3.4',
  conversation: 'support 3.1',
  complaint: 'support 3.2',
  dispute: 'support 3.3',
  service_notice: 'support 3.4',
  release: 'configuration 3.1',
  notice: 'configuration 3.2',
  institution: 'configuration 3.3',
  connector_use: 'connectors 3.1',
  connector: 'connectors 3.2',
  breaker: 'connectors 3.3',
  call: 'connectors 3.4',
  callback: 'connectors 3.5',
  incoming_file: 'connectors 3.6',
  credential: 'connectors 3.7',
  report_run: 'reporting 3.1',
  submission: 'reporting 3.2',
  message: 'messages 3.1',
  campaign: 'messages 3.2',
  run: 'migration 3.1',
  wave: 'migration 3.2',
  customer_switch: 'migration 3.3',
};
/** Described in sentences there, not in a table: a person of staff, a change, a finding, a stop order. */
const IN_TEXT = ['staff_person', 'change', 'finding', 'stop_order'];

export const readWords = () => readFileSync(join(PORTAL, 'kit/src/states/states.ts'), 'utf8');

export const readModule = (file: string) => readFileSync(join(MODULES, `${file}.md`), 'utf8');

/** The codes of the state tables of one section of a module file. */
function codesOf(place: string, read: (file: string) => string): Set<string> {
  const [file = '', section] = place.split(' ');
  const states = /^## 3\. States\n(.*?)(?=^## )/ms.exec(read(file))?.[1] ?? '';
  const part = section ? (states.split(/^### /m).find((s) => s.startsWith(`${section} `)) ?? '') : states;
  const cells = part
    .split('\n')
    .filter((line) => line.startsWith('|'))
    .flatMap((line) => line.split('|').slice(1, 3));
  return new Set(cells.flatMap((cell) => [...cell.matchAll(/`([a-z_]+)`/g)].map((m) => m[1] ?? '')));
}

/** Every difference between the dictionary of words and the module files. */
export function wordFaults(source = readWords(), read = readModule): string[] {
  const words = new Map(
    [...source.matchAll(/^ {2}(\w+): \{ (.*) \},$/gm)].map((m) => [
      m[1] ?? '',
      new Set([...(m[2] ?? '').matchAll(/(\w+): [gycporn]\(/g)].map((c) => c[1] ?? '')),
    ]),
  );
  const faults: string[] = [];
  for (const [entity, place] of Object.entries(PLACE)) {
    const known = words.get(entity);
    if (!known) {
      faults.push(`${entity}: not in states.ts`);
      continue;
    }
    const codes = codesOf(place, read);
    if (!codes.size) faults.push(`${entity}: no state found in ${place}`);
    for (const c of codes) if (!known.has(c)) faults.push(`${entity}: the state ${c} has no word`);
    for (const c of known) if (!codes.has(c)) faults.push(`${entity}: ${c} is no state in ${place}`);
  }
  for (const name of words.keys()) {
    if (!PLACE[name] && !IN_TEXT.includes(name)) faults.push(`${name}: belongs to no module file`);
  }
  return faults;
}

if (import.meta.main) {
  const faults = wordFaults();
  for (const fault of faults) console.error(fault);
  process.exit(faults.length ? 1 : 0);
}
