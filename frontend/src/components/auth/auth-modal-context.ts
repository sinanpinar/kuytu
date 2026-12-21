"use client";

import { createContext, useContext } from "react";

/**
 * Tells a form whether it is rendered inside an intercepted auth modal.
 *
 * The forms are shared between the full pages (`app/login/page.tsx`) and the intercepted copies
 * (`app/@modal/(.)login/page.tsx`), and one behaviour must differ: a link to another auth screen has
 * to swap the dialog's content inside a modal and load a page outside one (ADR-026). A context
 * keeps that decision out of the forms themselves — they ask, they do not guess from the URL.
 */
export const AuthModalContext = createContext(false);

/** `true` when the calling component sits inside an `AuthModal`. */
export function useIsInAuthModal(): boolean {
  return useContext(AuthModalContext);
}
