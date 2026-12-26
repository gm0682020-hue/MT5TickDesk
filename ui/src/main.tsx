import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { DockToastWindow } from './components/DockToastWindow';
import { JournalCornerWindow } from './components/JournalCornerWindow';
import './index.css';

const rootEl = document.getElementById('root');
if (!rootEl) {
  throw new Error('Root element #root not found');
}

const params =
  typeof window !== 'undefined'
    ? new URLSearchParams(window.location.search)
    : new URLSearchParams();
const isCornerJournal = params.get('window') === 'journal';
const isDockToast = params.get('view') === 'dock-toast';

createRoot(rootEl).render(
  <React.StrictMode>
    {isDockToast ? <DockToastWindow /> : isCornerJournal ? <JournalCornerWindow /> : <App />}
  </React.StrictMode>
);
