"use client";

import { useRouter } from "next/navigation";
import type { ReactNode } from "react";

import { useIsInAuthModal } from "@/components/auth/auth-modal-context";
import { authPath, goToAuthScreen, type AuthScreen } from "@/lib/auth/navigation";

type Props = {
  screen: AuthScreen;
  /** The `?next=` the current screen was opened with, so the choice survives the hop. */
  next?: string;
  className?: string;
  children: ReactNode;
};

/**
 * A link from one auth screen to another.
 *
 * Inside an intercepted modal it replaces the dialog's route, so the dialog stays and its content
 * changes (`router.replace`, so closing still returns to the page the reader came from). On a full
 * page it loads the other page instead: a soft navigation there would be caught by the
 * `@modal/(.)…` interceptor and open the other form in a dialog *on top of the login page*
 * (ADR-026).
 */
export function AuthSwitchLink({ screen, next, className, children }: Props) {
  const router = useRouter();
  const inModal = useIsInAuthModal();

  return (
    <button
      type="button"
      className={className}
      onClick={() => {
        if (inModal) {
          router.replace(authPath(screen, next));
          return;
        }
        goToAuthScreen(screen, next);
      }}
    >
      {children}
    </button>
  );
}
