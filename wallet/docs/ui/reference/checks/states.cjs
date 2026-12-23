/** States that need an action first: search, signing, comparing, revealing, stopping. A picture of each goes to shots/. */
const fs = require('node:fs');
const { chromium, each, open, finish } = require('./lib.cjs');
const button = (page, name) => page.getByRole('button', { name, exact: true }).click();
const answer = async (page, name) => { await page.getByRole('combobox', { name: 'What the phone of the sample answers' }).click(); await page.getByRole('option', { name }).click(); };
const JOBS = {
  find_by_number: ['today', 1280, async (p) => { await p.keyboard.press('Control+k'); await p.keyboard.type('mov_01jfq6y8t2m4x9pcv7wd3nt2m4'); }],
  find_an_action: ['today', 1280, async (p) => { await p.keyboard.press('Control+k'); await p.keyboard.type('block'); }],
  workspaces: ['today', 1280, (p) => button(p, 'Operations')],
  difference_in_the_books: ['today', 1280, async (p) => { await p.getByRole('combobox').first().click(); await p.getByRole('option', { name: 'Sample: difference' }).click(); }],
  source_of_a_figure: ['today', 1280, (p) => p.getByText('Covered 100% at three banks').click()],
  movement_done: ['movement', 1280, (p) => p.getByText('Let the network answer').click()],
  screening: ['queue', 1440, (p) => p.getByText('Name close to a list entry').click()],
  second_entry: ['queue', 1440, async (p) => { await p.getByText('Bank statement without').click(); await p.getByLabel('Type the amount again').fill('12000'); await p.getByText('Compare', { exact: true }).click(); }],
  dispute: ['queue', 1440, (p) => p.getByText('Paid twice at one shop').click()],
  reveal: ['queue', 1280, (p) => p.getByLabel('Show Phone number').click()],
  key_in_the_queue: ['queue', 1280, async (p) => { await p.keyboard.press('r'); await p.getByText('Touch your key').waitFor(); }],
  decided_in_the_queue: ['queue', 1280, async (p) => { await p.keyboard.press('r'); await p.getByText('The next item is open').waitFor(); }],
  sign: ['change', 1280, (p) => button(p, 'Sign')],
  signed: ['change', 1280, async (p) => { await button(p, 'Sign'); await button(p, 'Sign with your key'); await p.getByText('Signed at').waitFor(); }],
  second_look_signed: ['look', 1280, async (p) => { await button(p, 'Look and sign'); await button(p, 'Sign with your key'); await p.getByText('Signed at').waitFor(); }],
  stop_something: ['safety', 1280, (p) => button(p, 'Stop something')],
  earlier_day: ['ledger', 1280, async (p) => { await p.getByText('Show an earlier day').click(); await p.getByLabel('Choose M2XA-77PQ-04D').click(); }],
  stop_an_exit: ['system', 1280, async (p) => { await p.getByRole('button', { name: 'Stop' }).first().click(); await p.getByRole('combobox').first().click(); await p.getByRole('option').first().click(); }],
  phone_asked: ['waiting', 1280, async (p) => { await button(p, 'Ask my phone'); await p.getByText('Confirm on your phone').waitFor(); }],
  phone_said_yes: ['waiting', 1280, async (p) => { await button(p, 'Ask my phone'); await p.getByText('Everyone needed has agreed, and').waitFor(); }],
  phone_said_no: ['waiting', 1280, async (p) => { await answer(p, 'Sample: the phone refuses'); await button(p, 'Ask my phone'); await p.getByText('Refused on the phone').waitFor(); }],
  phone_silent: ['waiting', 390, async (p) => { await p.getByText('All items').click(); await answer(p, 'Sample: nobody answers'); await p.getByText('Highland Fuel PLC').first().click(); await button(p, 'Ask my phone'); await p.getByText('No message on the phone?').click(); await p.getByText('No answer came in time').waitFor(); }],
  next_after_yes: ['waiting', 1280, async (p) => { await p.keyboard.press('a'); await p.getByText('Everyone needed has agreed, and').waitFor(); await p.getByRole('dialog').getByRole('button', { name: 'Close', exact: true }).last().click(); await p.getByRole('heading', { name: 'Salaries, December', exact: true }).waitFor(); }],
  queue_on_a_phone: ['queue', 390, (p) => p.getByText('All items').click()],
};

(async () => {
  fs.mkdirSync('shots', { recursive: true });
  const browser = await chromium.launch();
  const faults = [];
  await each(Object.entries(JOBS), 6, async ([name, [view, width, act]]) => {
    const { page, errors, close } = await open(browser, view, { width, still: false });
    try { await act(page); } catch (e) { errors.push(String(e).slice(0, 200)); }
    await page.waitForTimeout(400);
    await page.screenshot({ path: `shots/${name}.png` });
    if (errors.length) faults.push(`${name}: ${errors.join('; ')}`);
    await close();
  });
  await browser.close();
  finish('states', Object.keys(JOBS).length, faults);
})();
