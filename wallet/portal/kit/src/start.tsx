// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import '@fontsource/ibm-plex-sans/300.css';
import '@fontsource/ibm-plex-sans/400.css';
import '@fontsource/ibm-plex-sans/500.css';
import '@fontsource/ibm-plex-sans/600.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';
import './ui/app.css';
import { CSPProvider } from '@base-ui/react/csp-provider';
import { type ReactNode, StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { createBrowserRouter, Navigate, RouterProvider } from 'react-router';
import { EmptyPage, type EmptyPageProps, Frame, type FrameProps } from './app/frame';
import { en } from './messages/en';

/** Draws a portal shell with its one page. Any other address leads back to that page. */
export function start(frame: FrameProps, page: EmptyPageProps): void {
  const root = document.getElementById('root');
  if (!root) return;
  document.documentElement.lang = en.lang;
  document.documentElement.dir = en.dir;
  const router = createBrowserRouter([
    {
      path: '/',
      element: <Frame {...frame} />,
      children: [
        { index: true, element: <EmptyPage {...page} /> },
        { path: '*', element: <Navigate to="/" replace /> },
      ],
    },
  ]);
  createRoot(root).render(
    <StrictMode>
      <CSPProvider disableStyleElements>
        <RouterProvider router={router} />
      </CSPProvider>
    </StrictMode>,
  );
}

/** Draws an application that reads its address itself. */
export function mount(app: ReactNode): void {
  const root = document.getElementById('root');
  if (!root) return;
  document.documentElement.lang = en.lang;
  document.documentElement.dir = en.dir;
  const router = createBrowserRouter([{ path: '*', element: app }]);
  createRoot(root).render(
    <StrictMode>
      <CSPProvider disableStyleElements>
        <RouterProvider router={router} />
      </CSPProvider>
    </StrictMode>,
  );
}
