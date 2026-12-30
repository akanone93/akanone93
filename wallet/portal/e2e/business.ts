// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Signs in to the business portal with a virtual passkey, against answers that the test writes. */
import type { Page } from '@playwright/test';
import { PAGES } from '../business/src/pages.gen';
import { OPENED_BY } from '../business/src/rights.gen';
import { Refuse } from '../operations/test/standin';

export const URL = 'http://localhost:4612';
export type World = { rights: string[]; answers: Record<string, unknown>; calls: { op: string; body: string }[] };

const NAMES: Record<string, string> = { biz_1: 'Sample Trading PLC', biz_2: 'Other Works PLC' };

function answerFor(world: World, op: string, body: Record<string, unknown>): unknown {
  if (op in world.answers) return world.answers[op];
  if (op === 'MerchantService/GetOwnMerchant') return { merchantId: 'mer_01m8qedc00e008000000000001' };
  const token = { token: 't', expiresAt: '2030-01-01T00:00:00Z' };
  switch (op) {
    case 'IdentityService/StartSignIn':
      return { sessionId: 'ses_1', expiresAt: '2030-01-01T00:00:00Z' };
    case 'IdentityService/GetChallenge':
      return { number: 'challenge', expiresAt: '2030-01-01T00:00:00Z' };
    case 'IdentityService/CompleteSignIn':
      return {
        session: { id: 'ses_1', partyId: 'pty_1' },
        token,
        roles: Object.keys(NAMES).map((actingFor) => ({ role: 'IDENTITY_ROLE_BUSINESS', actingFor })),
      };
    case 'IdentityService/SwitchRole':
      return { session: { id: `ses_${body.actingFor}` }, token };
    case 'IdentityService/RenewToken':
      return { token };
    case 'PartyService/ListRelations':
      return {
        relations: Object.keys(NAMES).map((toRef) => ({
          fromRef: 'pty_1',
          toRef,
          state: 'PARTY_RELATION_STATE_ACTIVE',
          rights: world.rights,
        })),
      };
    case 'PartyService/GetMasked':
      return { party: { partyId: body.partyId, displayName: NAMES[String(body.partyId)] } };
    case 'TrustService/SetEmergencyStop':
      return { received: true };
    default:
      return {};
  }
}

export async function open(page: Page, rights: string[], answers: World['answers'] = {}): Promise<World> {
  const world: World = { rights, answers, calls: [] };
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('WebAuthn.enable');
  const { authenticatorId } = await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
    },
  });
  const pair = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign']);
  const privateKey = Buffer.from(await crypto.subtle.exportKey('pkcs8', pair.privateKey)).toString('base64');
  await cdp.send('WebAuthn.addCredential', {
    authenticatorId,
    credential: {
      credentialId: Buffer.from('company-key').toString('base64'),
      isResidentCredential: true,
      rpId: 'localhost',
      privateKey,
      userHandle: Buffer.from('person').toString('base64'),
      signCount: 0,
    },
  });
  await page.route(`${URL}/wallet.v1.**`, async (route) => {
    const op = route.request().url().split('/wallet.v1.')[1] ?? '';
    const body = route.request().postData() ?? '{}';
    world.calls.push({ op, body });
    const answer = answerFor(world, op, JSON.parse(body));
    if (answer === null) return route.abort();
    if (answer instanceof Refuse) {
      return route.fulfill({ status: 403, json: { code: 'permission_denied', message: answer.code } });
    }
    await route.fulfill({ json: answer });
  });
  await page.goto(URL);
  return world;
}

export async function enter(page: Page, company = 'Sample Trading PLC') {
  await page.getByRole('button', { name: 'Sign in with a passkey' }).click();
  await page.getByRole('button', { name: `Act for ${company}` }).click();
  await page.getByRole('navigation', { name: 'Sections', exact: true }).waitFor();
}

/** Opens an address without loading the program again, which would end the session. */
export const visit = (page: Page, path: string) =>
  page.evaluate((to) => {
    history.pushState({}, '', to);
    dispatchEvent(new PopStateEvent('popstate'));
  }, path);

export const ALL = [
  ...new Set([...PAGES.flatMap((p) => p.rights), ...Object.values(OPENED_BY).flatMap((r) => r.split(' '))]),
];
