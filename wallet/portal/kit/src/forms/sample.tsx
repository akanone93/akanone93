// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { Combo } from './Combo';
import { FileCheck, type FileState } from './FileCheck';
import { MoneyField } from './MoneyField';
import { AreaField, CheckRow } from './text';

export default function FormsSample() {
  const [minor, setMinor] = useState<bigint | null>(null);
  const [note, setNote] = useState('');
  const [tick, setTick] = useState(false);
  const [bank, setBank] = useState<string | null>(null);
  const [file, setFile] = useState<FileState>({ step: 'none' });
  return (
    <div className="max-w-[480px] space-y-4">
      <MoneyField label="Amount" currency="ETB" value={minor} onChange={setMinor} />
      <output data-sample="minor" className="text-xs text-mist-400">
        {String(minor)}
      </output>
      <AreaField label="Reason" max={10} value={note} onChange={setNote} />
      <CheckRow checked={tick} onChange={setTick}>
        I have read the document
      </CheckRow>
      <Combo label="Branch" value={bank} onChange={setBank} options={[{ value: 'n', label: 'North branch' }]} />
      <FileCheck
        label="Salary list"
        accept=".csv"
        limit="At most 10,000 lines"
        state={file}
        onFile={(f) => setFile({ step: 'ready', name: f.name, lines: 3, errors: 1, warnings: 0 })}
        onRemove={() => setFile({ step: 'none' })}
      />
    </div>
  );
}
