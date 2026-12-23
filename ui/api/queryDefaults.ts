/** How TanStack Query treats everything the window asks Rust for. Used by `queries.ts`. */
import { keepPreviousData } from '@tanstack/query-core';

export const QUERY_DEFAULTS = {
  // winget is slow and the list only changes when something is installed: refresh on demand, not on focus.
  // Rust answers without a connection too; by default TanStack Query would hold every question back until Windows is
  // online again, and "Check again" would do nothing.
  queries: { refetchOnWindowFocus: false, retry: false, staleTime: Infinity, networkMode: 'always' },
  mutations: { networkMode: 'always' },
} as const;

/**
 * For a list whose key changes with every check for updates: the last one stays on screen until the new one is read.
 * Without it there is no list for a moment, which closes an open question and makes the selected app look uninstalled.
 */
export const KEEP_LAST_ANSWER = { placeholderData: keepPreviousData } as const;
