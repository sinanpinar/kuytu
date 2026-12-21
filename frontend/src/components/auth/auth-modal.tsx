"use client";

import { useRouter } from "next/navigation";
import { useCallback, useEffect, useId, useSyncExternalStore, type ReactNode } from "react";

import { AuthModalContext } from "@/components/auth/auth-modal-context";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

type Props = {
  title: string;
  description: string;
  children: ReactNode;
};

/**
 * Which dialog is currently on screen, shared by every `AuthModal` instance.
 *
 * Swapping one auth screen for another (`/login` → `/register` as a client transition) mounts the
 * new intercepted route before the old one has necessarily unmounted. Without this store both
 * portals exist for a frame — two dialogs, two backdrops, one above the other. Only the owner
 * renders; a modal that does not own the slot returns `null`, so the DOM can never hold two at once
 * (ADR-026).
 *
 * The last one to mount wins, which is what the browser history says happened.
 */
let activeId: string | null = null;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function publish(next: string | null): void {
  if (activeId === next) return;
  activeId = next;
  for (const listener of listeners) listener();
}

function getSnapshot(): string | null {
  return activeId;
}

/**
 * Nothing owns the slot while rendering on the server, so the content is always in the HTML: a
 * client that never hydrates still shows the form instead of an empty dialog.
 */
function getServerSnapshot(): string | null {
  return null;
}

/**
 * Modal shell for the auth routes (ADR-022, ADR-026).
 *
 * `/login`, `/register` and `/forgot-password` are real, shareable URLs; the intercepted copies in
 * `app/@modal/(.)…` render the same form inside this dialog when the reader navigates from the app
 * itself. Closing goes *back* rather than to a fixed route, so the page underneath — and the
 * browser history — stay exactly as they were.
 */
export function AuthModal({ title, description, children }: Props) {
  const router = useRouter();
  const id = useId();
  const owner = useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot);
  // `null` means "nobody claimed it yet" (server render, or the first client paint before the
  // effects run); that instance owns the slot so the form is never hidden while hydrating.
  const isOwner = owner === null || owner === id;

  useEffect(() => {
    publish(id);
    // Only release a slot this instance still holds: during a screen swap the incoming modal has
    // already claimed it, and clearing here would blank the dialog that replaced this one.
    return () => {
      if (activeId === id) publish(null);
    };
  }, [id]);

  const close = useCallback(() => {
    router.back();
  }, [router]);

  if (!isOwner) return null;

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="font-heading text-lg">{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <AuthModalContext.Provider value>{children}</AuthModalContext.Provider>
      </DialogContent>
    </Dialog>
  );
}
