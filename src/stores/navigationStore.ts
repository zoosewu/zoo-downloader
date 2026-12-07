// Navigation state management using Jotai
import { atom } from 'jotai';

export type PageType = 'main' | 'settings';

// Current page atom
export const currentPageAtom = atom<PageType>('main');

// Previous page for back navigation
export const previousPageAtom = atom<PageType | null>(null);

// Navigation parameters (e.g., pre-filled URL)
export const navigationParamsAtom = atom<Record<string, any>>({});

// The settings page's tab (SettingsPage), so others can open a given one.
export const settingsTabAtom = atom(0);
/** The "Site modules" tab. */
export const MODULES_SETTINGS_TAB = 3;
