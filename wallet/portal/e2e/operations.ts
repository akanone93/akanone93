// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Signs in to the operations portal with a virtual security key, against the stand-in of the modules. */
import type { Page } from '@playwright/test';
import { modules, type World } from '../operations/test/standin';

export const URL = 'http://localhost:4611';

async function securityKey(page: Page) {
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
      credentialId: Buffer.from('staff-key').toString('base64'),
      isResidentCredential: true,
      rpId: 'localhost',
      privateKey,
      userHandle: Buffer.from('staff').toString('base64'),
      signCount: 0,
    },
  });
}

export async function standIn(page: Page, state: World) {
  const transport = modules(state);
  await securityKey(page);
  await page.route(`${URL}/wallet.v1.**`, async (route) => {
    const request = route.request();
    const headers = await request.allHeaders();
    try {
      const answer = await transport(request.url(), { headers, body: request.postData() ?? '' });
      await route.fulfill({ status: answer.status, contentType: 'application/json', body: await answer.text() });
    } catch {
      await route.abort();
    }
  });
}

export async function signIn(page: Page) {
  await page.getByRole('button', { name: 'Sign in with your key' }).click();
  await page.getByRole('navigation', { name: 'Sections', exact: true }).waitFor();
}

/** Opens an address of the program without loading it again, which would end the session. */
export async function visit(page: Page, path: string) {
  await page.evaluate((to) => {
    history.pushState({}, '', to);
    dispatchEvent(new PopStateEvent('popstate'));
  }, path);
}
