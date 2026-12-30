// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-18: the file is sent as it is. Lines, sums and faults come from the server alone. */
import { wordsOf } from '@wallet/portal-kit/engine/words';
import { ChoiceField, TextField } from '@wallet/portal-kit/forms/Fields';
import { Button, Card } from '@wallet/portal-kit/ui/primitives';
import { useState } from 'react';
import { type Client, wire } from './tables';
import { partsOf } from './upload';

const codes = (name: string) => wire.statesOf(name).filter((c) => !c.endsWith('_UNSPECIFIED'));
const choices = (name: string) => codes(name).map((value) => ({ value, label: wordsOf(value) }));

export function SendFile({ client, rights }: { client: Client; rights: ReadonlySet<string> }) {
  const [file, setFile] = useState<File | null>(null);
  const [kind, setKind] = useState('');
  const [format, setFormat] = useState('');
  const [sourceWallet, setSourceWallet] = useState('');
  const [state, setState] = useState('');
  const [busy, setBusy] = useState(false);
  const salary = kind === 'BUSINESS_FILE_KIND_SALARIES';
  const allowed = rights.has(salary ? 'company.salary.create' : 'company.files.create');
  const send = async () => {
    if (!file || !kind || !format || !sourceWallet) return setState('Choose the file, its kind, form and account.');
    setBusy(true);
    const bytes = new Uint8Array(await file.arrayBuffer());
    const parts = await partsOf(bytes, kind, file.name.endsWith('.xml') ? 'application/xml' : 'text/csv');
    let done = 'The file is empty.';
    for (const [i, part] of parts.entries()) {
      setState(`Sending part ${i + 1} of ${parts.length}.`);
      const request = { part, kind, format, sourceWallet };
      const found = await client.call('business.UploadFile', request, crypto.randomUUID());
      // A part that is not confirmed ends the upload: a file never appears with fewer lines (PRT-541).
      if (found.kind !== 'ok') {
        done = found.kind === 'refused' ? found.refusal.text : 'Not known. Look at Files before you send it again.';
        break;
      }
      done = found.value.complete === true ? 'The file has arrived.' : 'The server has not said that it is complete.';
    }
    setState(done);
    setBusy(false);
  };
  return (
    <Card>
      <label>
        File
        <input type="file" accept=".csv,.xml" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
      </label>
      <ChoiceField label="Kind" value={kind} onChange={setKind} choices={choices('BusinessFileKind')} />
      <ChoiceField label="Form" value={format} onChange={setFormat} choices={choices('BusinessFileFormat')} />
      <TextField label="From account" value={sourceWallet} onChange={setSourceWallet} />
      <Button variant="primary" disabled={busy || (kind !== '' && !allowed)} busy={busy} onClick={send}>
        Send the file
      </Button>
      {kind !== '' && !allowed && <p role="alert">The rights of this user do not allow this kind of file.</p>}
      {state && <p role="status">{state}</p>}
    </Card>
  );
}
