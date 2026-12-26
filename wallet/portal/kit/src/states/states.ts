// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Every state of the wallet system as a word and a colour. One meaning has one colour in every list:
 * cyan waits for somebody, purple is being looked at, yellow is in motion, orange is unsure,
 * green is done or working, red is refused or stopped, gray has ended without effect, blue is changed.
 * The codes are those of the module files; words.test.ts compares the two.
 */
import type { StatusMap, TagColor } from '../ui/primitives';

type Entry = [word: string, color: TagColor];
const g = (label: string): Entry => [label, 'green'];
const y = (label: string): Entry => [label, 'yellow'];
const c = (label: string): Entry => [label, 'cyan'];
const p = (label: string): Entry => [label, 'purple'];
const o = (label: string): Entry => [label, 'orange'];
const r = (label: string): Entry => [label, 'red'];
const n = (label: string): Entry => [label, 'gray'];

const ALL = {
  /* Money */
  movement: { received: y('Received'), checking: y('Being checked'), awaiting_approval: c('Waits for approval'), held: p('Held for review'), authorised: y('Approved'), dispatched: y('Sent out'), pending: o('Outcome open'), completed: g('Done'), refused: r('Refused'), failed: r('Not carried out'), cancelled: n('Cancelled'), expired: n('Expired') },
  verdict: { waiting: c('Second check runs'), proven: g('Proven'), unproven: o('Proof missing'), false: r('Does not fit') },
  hold: { active: y('Held'), captured: g('Taken'), released: n('Free again'), expired: n('Expired') },
  ledger_account: { open: g('Open'), debit_blocked: o('No debits'), credit_blocked: o('No credits'), blocked: r('Blocked'), closed: n('Closed') },
  business_day: { open: y('Open'), closing: y('Closing'), closed: g('Closed and signed') },
  wallet: { pending: c('Being opened'), active: g('Active'), restricted: o('Restricted'), dormant: n('Dormant'), closed: n('Closed') },
  restriction: { active: o('In force'), lifted: n('Lifted'), ended: n('Ended') },
  unclaimed: { kept: y('Kept'), claimed: p('Claimed'), paid: g('Paid out'), handed_over: g('Handed to the authority') },
  estate: { prepared: c('Waits for signatures'), rejected: r('Rejected'), released: y('Released'), paid: g('Paid out') },
  adjustment: { prepared: c('Waits for signatures'), second_approved: c('One signature left'), approved: y('Approved'), posted: g('Posted'), failed: r('Not posted'), rejected: r('Rejected'), expired: n('Expired'), withdrawn: n('Withdrawn') },
  batch: { open: y('Collecting'), closed: c('Waits for approval'), carried: n('Carried forward'), approved: y('Approved'), held: o('On hold'), paying: y('Being paid'), paid: g('Paid'), failed: r('Not paid') },
  statement: { received: y('Received'), compared: g('Compared'), replaced: n('Replaced') },
  exception: { open: o('To explain'), proposed: c('Waits for a second person'), resolved: g('Explained') },
  position: { normal: g('Normal'), warned: o('Near the cap'), cut_off: r('Cap reached') },

  /* Customers */
  party: { prospect: n('Not a customer yet'), active: g('Active'), restricted: o('Restricted'), deceased: n('Deceased'), closed: n('Closed'), erased: n('Erased') },
  relation: { proposed: c('Asked'), active: g('Active'), suspended: o('Suspended'), ended: n('Ended') },
  contact: { pending: c('Not confirmed'), verified: g('Confirmed'), replaced: n('Replaced'), removed: n('Removed') },
  document: { valid: g('Valid'), expiring: o('Expires soon'), expired: r('Expired'), replaced: n('Replaced') },
  phone_change: { requested: c('Asked'), cooling_off: c('Waiting time runs'), completed: g('Changed'), cancelled: n('Cancelled') },
  number_claim: { waiting_holder: c('Waits for the holder'), checking: p('Being checked'), waiting_decision: c('To decide'), kept: g('Stays'), transferred: g('Given to the new holder'), rejected: r('Rejected'), expired: n('Expired') },
  duplicate: { open: c('To compare'), merge_proposed: c('Waits for a second person'), merged: g('Merged'), distinct: g('Two persons') },
  application: { started: n('Started'), collecting: y('In progress'), checking: y('Being checked'), review: p('With a person'), approved: g('Approved'), refused: r('Refused'), completed: g('Customer'), abandoned: n('Left'), expired: n('Expired') },
  verification: { requested: y('Asked'), passed: g('Passed'), failed: r('Failed'), unclear: o('Unclear'), not_available: o('No answer') },
  closure: { waiting: c('Waiting time runs'), closing: y('Closing'), closed: n('Closed'), cancelled: n('Taken back') },
  access: { open: g('Open'), blocked: r('Blocked'), read_only: o('Reading only'), closed: n('Closed') },
  phone: { registered: c('Not trusted yet'), trusted: g('Trusted'), limited: o('Limited'), blocked: r('Blocked'), removed: n('Removed') },
  session: { starting: y('Signing in'), active: g('Signed in'), locked: c('Locked'), ended: n('Ended') },
  recovery: { proving: y('Proofs are collected'), waiting: c('Waiting time runs'), review: p('To decide'), ready: g('New PIN possible'), completed: g('Done'), refused: r('Refused'), stopped: r('Stopped'), expired: n('Expired') },
  approval: { open: c('Waits for the person'), partial: c('One proof is missing'), review: p('With a person'), granted: y('Given'), used: g('Used'), refused: r('Refused'), cancelled: n('Cancelled'), expired: n('Expired') },
  emergency_stop: { none: g('No stop'), active: r('Stopped'), lifting: c('Being lifted') },
  consent: { given: g('Given'), withdrawn: n('Withdrawn'), expired: n('Expired'), replaced: n('Replaced') },
  privacy_request: { received: c('Identity to confirm'), identity_confirmed: c('To start'), running: y('In progress'), waiting: c('Waiting'), finished: g('Done'), refused: r('Refused') },
  legal_hold: { active: o('In force'), lifted: n('Lifted') },
  data_incident: { open: r('To assess'), assessed: o('Assessed'), notified: y('Authority informed'), closed: n('Closed') },

  /* Products */
  card: { requested: c('Fee to pay'), approved: y('Approved'), producing: y('Being made'), sent: y('On its way'), active: g('Active'), frozen: c('Paused by the holder'), blocked: r('Blocked'), replaced: n('Replaced'), cancelled: n('Cancelled'), expired: n('Expired') },
  authorisation: { held: y('Held'), cleared: g('Paid'), refused: r('Refused'), reversed: n('Taken back'), expired: n('Expired') },
  loan_application: { started: n('Started'), submitted: y('Sent'), checking: y('Being checked'), waiting_documents: c('Document missing'), review: p('With a person'), offered: c('Offer open'), accepted: g('Accepted'), refused: r('Refused'), withdrawn: n('Withdrawn'), expired: n('Expired') },
  loan: { accepted: y('Accepted'), disbursing: y('Being paid out'), active: g('Running'), overdue: r('Overdue'), restructured: o('New schedule'), repaid: g('Repaid'), written_off: n('Written off'), cancelled: n('Cancelled') },
  goal: { open: y('Saving'), reached: g('Reached'), closed: n('Closed') },
  deposit: { opening: y('Being opened'), open: g('Running'), failed: r('Not opened'), matured: c('At its end'), renewed: g('Renewed'), closing: y('Closing'), closed: n('Closed early'), paid_out: g('Paid out') },
  group: { forming: c('Forming'), active: g('Active'), closing: y('Closing'), closed: n('Closed'), cancelled: n('Cancelled') },
  policy: { buying: y('Being bought'), active: g('In force'), rejected: r('Refused'), lapsed: o('Lapsed'), cancelled: n('Cancelled'), ended: n('Ended') },
  claim: { sending: y('Being sent'), received: y('With the insurer'), information_needed: c('Papers missing'), accepted: g('Accepted'), declined: r('Declined'), paid: g('Paid'), closed: n('Closed') },
  biller: { active: g('Works'), disturbed: o('Disturbed'), stopped: r('Stopped') },
  token: { awaited: o('Outstanding'), ready: g('Delivered'), missing: r('Missing') },
  schedule: { active: g('Active'), paused: c('Paused'), cancelled: n('Cancelled'), finished: n('Finished') },
  remittance: { sent: y('Sent'), ready: c('Ready for pick-up'), paid_out: g('Paid out'), cancel_requested: o('Cancel asked'), returned: r('Sent back') },
  recall: { asked: c('Asked'), accepted: g('Money comes back'), refused: r('Refused'), no_answer: o('No answer'), case: p('Became a case') },

  /* Partners in business */
  agent: { applied: c('Applied'), checking: p('Being checked'), approved: y('Approved'), training: y('In training'), active: g('Active'), suspended: r('Suspended'), terminating: y('Ending'), terminated: n('Ended') },
  outlet: { setup: y('Being set up'), open: g('Open'), paused: c('Paused'), closed_temporarily: c('Closed for a time'), suspended: r('Suspended'), closed: n('Closed') },
  hand_over: { not_due: n('Not due'), awaiting: c('Cash to hand over'), handed_over: g('Handed over'), unconfirmed: o('Not confirmed'), disputed: r('Disputed'), resolved: g('Decided') },
  merchant: { applied: c('Applied'), checking: p('Being checked'), approved: y('Contract open'), active: g('Active'), restricted: o('Restricted'), suspended: r('Suspended'), closed: n('Closed') },
  dispute_notice: { notified: c('Answer needed'), evidence_submitted: y('Papers sent'), accepted: n('Accepted'), won: g('Won'), lost: r('Lost'), expired: n('Expired') },
  partner: { applied: c('Applied'), checking: p('Being checked'), approved: y('Approved'), active: g('Active'), suspended: r('Suspended'), ended: n('Ended') },
  mini_app: { draft: n('Draft'), submitted: c('To review'), testing: p('Being tested'), approved: y('Approved'), rolling_out: y('Rolling out'), live: g('Live'), stopped: r('Stopped'), retired: n('Retired') },
  offer: { scheduled: c('Planned'), running: g('Running'), paused: c('Paused'), ended: n('Ended') },
  company: { active: g('Active'), suspended: r('Suspended'), closing: y('Closing'), closed: n('Closed') },
  company_user: { invited: c('Invited'), active: g('Active'), suspended: r('Suspended'), removed: n('Removed'), expired: n('Not accepted') },
  order: { draft: n('Draft'), waiting: c('Waits for approval'), approved: y('Approved'), executing: y('Being carried out'), done: g('Done'), declined: r('Declined'), withdrawn: n('Withdrawn'), expired: n('Expired') },
  payment_file: { uploaded: y('Uploaded'), checking: y('Being checked'), rejected: r('Cannot be used'), checked: c('Checked'), submitted: c('Waits for approval'), approved: y('Approved'), scheduled: y('Planned'), executing: y('Being carried out'), finished: g('Finished'), stopped: r('Stopped'), discarded: n('Discarded') },
  supplier: { proposed: c('Second person needed'), waiting_period: c('Waiting time runs'), active: g('Active'), removed: n('Removed') },
  invoice: { draft: n('Draft'), sent: y('Sent'), seen: y('Seen'), overdue: r('Overdue'), partly_paid: o('Partly paid'), paid: g('Paid'), cancelled: n('Cancelled') },
  collection: { open: y('Open'), closed: g('Closed'), cancelled: n('Cancelled') },

  /* Work and control */
  item: { new: c('New'), claimed: p('In work'), waiting: c('Waits for an answer'), proposed: c('Waits for a second person'), returned: o('Sent back'), escalated: r('Escalated'), decided: g('Decided') },
  case: { open: c('New'), assigned: p('In work'), waiting: c('Waits for an answer'), proposed: c('Waits for a second person'), decided: g('Decided') },
  screening: { requested: y('Being compared'), clear: g('No match'), unclear: o('To compare'), match: r('Match'), no_match: g('Not the same') },
  list_entry: { proposed: c('Waits for a second person'), provisional: o('For the time being'), active: g('In force'), ended: n('Ended') },
  conversation: { open: c('New'), waiting_staff: c('Our turn'), waiting_customer: n('Their turn'), solved: g('Solved'), closed: n('Closed') },
  complaint: { received: c('New'), checking: p('In work'), waiting_customer: c('Question sent'), escalated: r('Escalated'), answered: g('Answered'), reopened: o('Opened again'), closed: n('Closed') },
  dispute: { opened: c('New'), collecting: p('Facts are collected'), waiting_other_side: c('Other side is asked'), deciding: p('To decide'), decided: g('Decided'), appealed: o('Appealed'), closed: n('Closed') },
  fraud_report: { open: r('Open'), decided: g('Decided'), withdrawn: n('Withdrawn'), closed: n('Closed') },
  change: { waiting: c('Waits for signatures'), approved: y('Signed'), applied: g('In effect'), objected: r('Objected'), withdrawn: n('Withdrawn'), expired: n('Expired') },
  staff_person: { invited: c('Invited'), active: g('Active'), suspended: r('Suspended'), left: n('Left') },
  release: { draft: n('Draft'), checked: c('Checked'), approved: y('Signed'), scheduled: y('Planned'), active: g('In force'), replaced: n('Replaced'), withdrawn: n('Withdrawn') },
  notice: { announced: c('Announced'), running: y('Running'), ended: n('Ended'), cancelled: n('Cancelled') },
  institution: { created: n('Created'), configuring: y('Being set up'), testing: y('In test'), live: g('Live'), suspended: r('Suspended'), closing: y('Closing'), closed: n('Closed') },
  connector_use: { prepared: c('Prepared'), active: g('In use'), draining: y('Running out'), retired: n('Retired') },
  connector: { closed: r('Closed'), degraded: o('Slow or limited'), healthy: g('Works'), paused: c('Paused') },
  breaker: { passing: g('Passes'), blocking: r('Blocks'), probing: o('Tries again') },
  call: { waiting: c('Waits to be sent'), sending: y('Being sent'), not_executed: n('Not sent'), done: g('Done'), refused: r('Refused'), accepted: y('Accepted'), unknown: o('Outcome open'), given_up: n('Given up') },
  callback: { stored: y('Received'), waiting: c('Waits for its call'), handled: g('Handled'), unmatched: o('Belongs to nothing'), dismissed: n('Dismissed') },
  incoming_file: { expected: n('Expected'), missing: r('Missing'), received: y('Received'), refused: r('Refused'), changed: o('Changed'), waiting: c('Waits for an earlier one'), processing: y('Being read'), processed: g('Read'), dismissed: n('Dismissed') },
  credential: { prepared: c('Prepared'), current: g('In use'), rejected: r('Rejected'), previous: y('Ends soon'), removed: n('Removed') },
  report_run: { queued: c('Waits'), running: y('Being made'), ready: g('Ready'), blocked: o('Waits for a proof'), failed: r('Failed'), cancelled: n('Cancelled'), expired: n('Deleted') },
  submission: { open: c('To prepare'), prepared: c('To approve'), approved: y('Approved'), sending: y('Being sent'), submitted: g('Handed in'), overdue: r('Overdue') },
  export: { requested: c('Waits for a second person'), approved: y('Being made'), rejected: r('Rejected'), ready: g('Ready'), expired: n('Deleted') },
  message: { created: y('Created'), queued: y('Waits'), sent: y('Sent'), delivered: g('Delivered'), read: g('Read'), failed: r('Not delivered'), expired: n('Expired') },
  campaign: { draft: n('Draft'), estimated: c('Estimated'), trial: y('Trial runs'), approved: y('Approved'), running: y('Running'), paused: c('Paused'), stopped: r('Stopped'), finished: g('Finished') },
  service_notice: { published: o('Shown'), over: g('Over'), withdrawn: n('Withdrawn') },
  run: { prepared: c('Prepared'), checked: c('Checked'), trial: y('Trial runs'), approved: y('Approved'), running: y('Running'), compared: c('To accept'), failed: r('Failed'), accepted: g('Accepted'), rolled_back: r('Undone'), finished: g('Finished') },
  wave: { planned: c('Planned'), open: y('Open'), stopped: r('Stopped'), done: g('Done') },
  customer_switch: { old_leading: n('Old system'), switching: y('Moving'), new_leading: g('New system'), closed_old: g('Old one closed') },
  finding: { open: r('Open'), confirmed: r('Confirmed'), dismissed: n('Dismissed'), closed: n('Closed') },
  stop_order: { active: r('Stopped'), lifted: n('Lifted'), ended: n('Ended') },
} satisfies Record<string, Record<string, Entry>>;

export type Entity = keyof typeof ALL;

/** The map of one entity, for the standard's `StatusChip`: `<StatusChip state={x} map={states('movement')} />`. */
export function states(entity: Entity): StatusMap {
  return Object.fromEntries(Object.entries(ALL[entity]).map(([k, [label, color]]) => [k, { label, color }]));
}
