// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The sample portal of the kit: every folder of a part that has a sample.tsx is one page.
 * The address chooses the page and the direction: ?page=money&dir=rtl. All figures are invented.
 */
import '@fontsource/ibm-plex-sans/300.css';
import '@fontsource/ibm-plex-sans/400.css';
import '@fontsource/ibm-plex-sans/500.css';
import '@fontsource/ibm-plex-sans/600.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';
import '../src/ui/app.css';
import { CSPProvider } from '@base-ui/react/csp-provider';
import { type ComponentType, StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

const found = import.meta.glob<{ default: ComponentType }>('../src/*/sample.tsx', { eager: true });
const pages = new Map(Object.entries(found).map(([path, m]) => [path.split('/')[2] ?? path, m.default]));
const query = new URLSearchParams(location.search);
const chosen = query.get('page') ?? '';
const dir = query.get('dir') === 'rtl' ? 'rtl' : 'ltr';
document.documentElement.dir = dir;
const Page = pages.get(chosen);
const root = document.getElementById('root');
if (root) {
  createRoot(root).render(
    <StrictMode>
      <main className="mx-auto max-w-[1280px] px-4 pb-12 pt-5 sm:px-6 lg:px-8">
        <nav aria-label="Samples" className="mb-4 flex flex-wrap gap-4 text-xs">
          {[...pages.keys()].map((name) => (
            <a
              key={name}
              href={`?page=${name}&dir=${dir}`}
              className="inline-flex min-h-8 items-center text-link hover:underline"
            >
              {name}
            </a>
          ))}
        </nav>
        <h1 className="mb-6 text-2xl font-normal leading-8">{chosen || 'Kit samples'}</h1>
        <CSPProvider disableStyleElements>{Page && <Page />}</CSPProvider>
      </main>
    </StrictMode>,
  );
}
