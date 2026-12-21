"use client";

import { useSyncExternalStore } from "react";

import { NetworkSlot } from "@/components/ads/network-slot";
import type { AdSlotConfig } from "@/lib/api/catalog";
import { t } from "@/lib/i18n";

/** Where "this reader dismissed the band" lives. Session storage, so it returns next visit. */
const DISMISSED_KEY = "kuytu:ad-band-dismissed";

/** Same-tab dismissal does not fire `storage`, so the close button announces itself. */
const DISMISS_EVENT = "kuytu:ad-band-dismissed";

/**
 * The band is the phone band. From `md` up there is no tab bar for it to sit above, so it must not
 * be on screen at all — the wrapper's `md:hidden` already conceals it, and this gate makes the rule
 * hold even if that class is ever dropped (the concealed slot would measure 0 px and mount nothing,
 * but a reader on a desktop should never be shown a pinned band either). ADR-142.
 */
const WIDE_QUERY = "(min-width: 768px)";

function subscribe(onChange: () => void): () => void {
  window.addEventListener(DISMISS_EVENT, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(DISMISS_EVENT, onChange);
    window.removeEventListener("storage", onChange);
  };
}

function readDismissed(): boolean {
  try {
    return window.sessionStorage.getItem(DISMISSED_KEY) === "1";
  } catch {
    // Storage disabled: the band shows, and the close button is still the escape.
    return false;
  }
}

/** The server has no storage; it renders the band and the client corrects it on hydration. */
const serverDismissed = () => false;

function subscribeWide(onChange: () => void): () => void {
  const media = window.matchMedia(WIDE_QUERY);
  media.addEventListener("change", onChange);
  return () => media.removeEventListener("change", onChange);
}

function readWide(): boolean {
  return window.matchMedia(WIDE_QUERY).matches;
}

/** The server cannot know the viewport; the wrapper's `md:hidden` hides it until hydration. */
const serverWide = () => false;

/**
 * The mobile band, pinned to the bottom of a chapter.
 *
 * **Off by default.** The reader renders it only when `NEXT_PUBLIC_AD_STICKY` is on, because a band
 * that follows a reader down the page is the single most intrusive placement here — it deserves an
 * explicit opt-in, and the page passes that verdict down as a prop rather than this component reading
 * the environment (a client component cannot).
 *
 * Three rules, all of them about the reader rather than the revenue:
 *
 * - **Dismissible, always.** No configuration turns the close button off; a band a reader cannot
 *   remove is a trap, and it loses the visit that pays for the impression.
 * - **Once per session.** The dismissal is remembered for the session, so a reader who closes it is
 *   not asked again on the next chapter.
 * - **The close button comes first in the DOM**, so a keyboard or screen-reader user reaches it
 *   before the creative.
 *
 * It renders the **mobile banner zone** (300×50): the vendor's Sticky Banner format publishes no
 * 320×50, so the pinning is CSS and the creative is an ordinary mobile banner.
 */
export function ReaderStickyBand({ slot, keywords }: { slot?: AdSlotConfig; keywords?: string[] }) {
  // `useSyncExternalStore` rather than an effect: the dismissal is external state, and reading it in
  // `useState` would either break prerendering or trip React's "no setState in an effect" rule.
  const dismissed = useSyncExternalStore(subscribe, readDismissed, serverDismissed);
  const wide = useSyncExternalStore(subscribeWide, readWide, serverWide);

  if (!slot || dismissed || wide) return null;

  const dismiss = () => {
    try {
      window.sessionStorage.setItem(DISMISSED_KEY, "1");
    } catch {
      // Nothing to remember — hide it for this page view at least.
    }
    window.dispatchEvent(new Event(DISMISS_EVENT));
  };

  // Above the mobile tab bar, not behind it: both are `fixed … z-40`, so a band at `bottom-0` was
  // covered by the navigation (measured 2026-12-07). The tab bar reserves `2.75rem` (min-h-11) plus
  // the safe-area inset, so the band sits on top of that. Hidden from `md` up, matching the tab
  // bar's own breakpoint.
  return (
    <div
      data-ad-band="sticky"
      className="fixed inset-x-0 bottom-[calc(2.75rem+env(safe-area-inset-bottom))] z-40 flex items-center justify-center gap-2 border-t border-border bg-background/95 p-2 backdrop-blur md:hidden"
    >
      <button
        type="button"
        onClick={dismiss}
        aria-label={t("ads.dismiss")}
        className="flex size-8 shrink-0 items-center justify-center rounded-full border border-border text-muted-foreground hover:bg-muted hover:text-foreground"
      >
        ✕
      </button>
      <NetworkSlot slot={slot} keywords={keywords} className="border-0 bg-transparent p-0" />
    </div>
  );
}
