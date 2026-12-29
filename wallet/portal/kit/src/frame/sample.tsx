// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { Home, Landmark } from 'lucide-react';
import { useState } from 'react';
import { BrowserRouter } from 'react-router';
import { CommandPalette } from './CommandPalette';
import { FindButton } from './FindButton';
import { Onward, SubjectBar } from './SubjectBar';
import { WorkspaceLayout } from './WorkspaceLayout';
import { WorkspaceSwitch } from './WorkspaceSwitch';

export default function FrameSample() {
  const [folded, setFolded] = useState(false);
  const [open, setOpen] = useState(false);
  const [log, setLog] = useState('');
  return (
    <BrowserRouter>
      <output data-sample="log" className="text-xs text-mist-400">
        {log}
      </output>
      <div className="flex items-center gap-3">
        <WorkspaceSwitch
          current="ops"
          items={[{ key: 'ops', name: 'Operations', line: 'Daily work', icon: Home, to: '/' }]}
        />
        <FindButton onOpen={() => setOpen(true)} />
      </div>
      <CommandPalette
        open={open}
        onOpenChange={setOpen}
        onFind={(_text, kind) => setLog(`find ${kind}`)}
        commands={[
          { key: 'a', group: 'go', right: true, label: 'Today', icon: Home, run: () => setLog('today') },
          { key: 'b', group: 'do', right: false, label: 'Close the books', icon: Landmark, run: () => setLog('close') },
        ]}
      />
      <WorkspaceLayout
        label="Sections"
        folded={folded}
        onFold={setFolded}
        groups={[{ label: 'Work', items: [{ to: '/', label: 'Today', icon: Home, count: 3, urgent: true }] }]}
      >
        <SubjectBar mark="A" name="A customer" line="Level 1" />
        <Onward to="/next" title="Movements" note="Of this customer" />
      </WorkspaceLayout>
    </BrowserRouter>
  );
}
