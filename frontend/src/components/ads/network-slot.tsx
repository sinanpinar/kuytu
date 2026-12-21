"use client";

import { usePathname } from "next/navigation";
import { useEffect, useMemo, useRef, useState } from "react";

import { AdFrame } from "@/components/ads/ad-frame";
import { withTags } from "@/lib/ads/placements";
import type { AdSlotConfig } from "@/lib/api/catalog";
import { t } from "@/lib/i18n";

/** How far ahead of the viewport a frame may be mounted. */
const LAZY_ROOT_MARGIN = "200px";

/**
 * One box the slot could show: one zone, one size, never a scaled one.
 *
 * `key` is the zone's frame URL **without** the `tags` parameter — the identity of the inventory the
 * network counts — while `src` is the URL the frame actually loads. Two slots on one page asking
 * for the same zone are asking for the same inventory (ADR-142).
 */
type Box = { key: string; src: string; width: number; height: number };

/** What the slot shows after claiming: a box, or nothing — possibly because the zone is taken. */
type Assignment = { box: Box | null; skipped: boolean };

const NOTHING: Assignment = { box: null, skipped: false };

/**
 * The zones already claimed on each page (ADR-142).
 *
 * A zone is inventory: the network counts one impression per frame it serves. Two slots of the same
 * page falling back to the same zone — measured on `/` at 900 px and 390 px, where the hero band and
 * the footer band both landed on the same width tier — show the same creative twice and report two
 * impressions for one reader. So a frame URL is claimed by exactly one slot per page; a slot whose
 * every tier is already claimed mounts no frame at all, keeps its reserved height and carries
 * `data-ad-skipped="duplicate-zone"`.
 *
 * Module scope because the slots are siblings: neither can see the other's state. The claim is
 * keyed by the pathname so a client-side navigation starts from a clean page even while the
 * outgoing tree is still unmounting; a slot releases its claims when it unmounts or re-measures.
 */
const claims = new Map<string, object>();

function claimZone(page: string, zone: string, owner: object): boolean {
  const key = `${page}\u0000${zone}`;
  const holder = claims.get(key);
  if (holder !== undefined && holder !== owner) return false;
  claims.set(key, owner);
  return true;
}

function releaseZones(owner: object): void {
  for (const [key, holder] of claims) {
    if (holder === owner) claims.delete(key);
  }
}

/**
 * The third-party banner for one placement.
 *
 * The slot arrives already resolved: the server built the `src` and the narrow-viewport one, so
 * nothing here knows a provider, a zone id or a URL path. The only thing added is the `tags`
 * parameter, which is how an auction learns what the page is about (ADR-133); the path, the zone and
 * the size stay exactly as the server assembled them.
 *
 * **The container decides the size, and the choice is measured, not assumed (ADR-133).** A 900×250
 * document squeezed by `max-width: 100%` into a 932 px column is not a small banner, it is a
 * distorted one — the vendor serves a creative drawn for the size it was asked for. So the available
 * width is read with `ResizeObserver`:
 *
 * - `available ≥ width` → the wide box;
 * - otherwise `available ≥ width_mobile` → the narrow box;
 * - otherwise **nothing** — no frame, and the card keeps a reserved height so the page does not
 *   collapse (`data-ad-empty="true"`).
 *
 * **One zone, one frame per page (ADR-142).** The tiers are only candidates: the widest that fits
 * may already be claimed by another slot on the same page, in which case the next tier is tried and,
 * if that is taken too, nothing mounts (`data-ad-skipped="duplicate-zone"` with the box still
 * reserved). A zone mounted twice shows the same creative twice and counts two impressions for one
 * reader — measured on `/` at 900 px and 390 px before the claim existed.
 *
 * Three ways to show a different creative on a phone, and none of them is acceptable: `hidden
 * md:block` and "two frames, one hidden" both still **load** the concealed frame, which is a counted
 * impression and therefore a policy violation; guessing on the server from `User-Agent` is wrong for
 * a tablet held sideways.
 *
 * **Lazy, but not invisible.** The mount is held until the card is within 200 px of the viewport, so
 * a reader who stops above it never pays for it; `loading="lazy"` is the browser's own half of the
 * same rule. The reserved box is the real size, so mounting costs no layout shift.
 *
 * Four properties the frame deliberately has:
 *
 * - **No `sandbox`.** A creative needs scripts, cookies and navigation inside its own document. A
 *   sandbox that looks safer renders an empty box, and a slot that silently shows nothing is worse
 *   than no slot: it hides a broken integration.
 * - **No `referrerPolicy` override.** Our document already sends `strict-origin-when-cross-origin`,
 *   so the network learns `https://kuytu.com` but not the story slug or the chapter order.
 * - **No CSS concealment.** Where a slot cannot fit, it is not mounted at all.
 * - **One frame, ever.** Exactly one is mounted, so a re-render cannot buy a second impression.
 */

export function NetworkSlot({
  slot,
  keywords,
  className,
}: {
  slot: AdSlotConfig;
  keywords?: readonly string[];
  className?: string;
}) {
  const {
    src,
    src_mid: srcMid,
    src_mobile: srcMobile,
    width,
    height,
    width_mid: widthMid,
    height_mid: heightMid,
    width_mobile: widthMobile,
    height_mobile: heightMobile,
    wide_min_viewport: wideMinViewport,
  } = slot;
  const pathname = usePathname();
  const measurer = useRef<HTMLDivElement>(null);
  // This slot's share of the page's zone claims; a stable object for the instance's lifetime.
  const owner = useRef<object>({});
  const [available, setAvailable] = useState<number | null>(null);
  const [viewportWidth, setViewportWidth] = useState<number | null>(null);
  const [inRange, setInRange] = useState(false);
  const [assignment, setAssignment] = useState<Assignment>(NOTHING);

  // The viewport width, which is the one thing `ResizeObserver` on the container cannot answer: a
  // 300 px rail sits in a 1440 px window and in a 390 px one, and both containers are wider than
  // 300 px, so only the window can tell the 300×500 skyscraper from the 300×250 phone banner
  // (ADR-135). Tracked rather than read through `matchMedia` because the floor is a number.
  useEffect(() => {
    const update = () => setViewportWidth(window.innerWidth);
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  // The width the card actually gets, which is what decides whether a wide creative fits. Measured
  // rather than inferred from a media query: the same placement sits in a 300 px rail on one page
  // and in a full-width band on another, and a breakpoint cannot tell those two apart.
  //
  // `ResizeObserver` calls back once as soon as it starts observing, so the first measurement needs
  // no state write inside the effect body — which React refuses for good reason.
  useEffect(() => {
    const node = measurer.current;
    if (!node) return;
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry) setAvailable(entry.contentRect.width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  // Mount only what is about to be seen. One-shot: once the reader is near the slot the frame stays
  // mounted, because unmounting and remounting on the way back would double-count. The observer
  // reports the current intersection immediately, so a slot already in view mounts on the first tick.
  useEffect(() => {
    const node = measurer.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setInRange(true);
          observer.disconnect();
        }
      },
      { rootMargin: LAZY_ROOT_MARGIN },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  /**
   * Every box that fits, widest first: 900 → 728 → 300 for the footer band, or 300×500 → 300×250 for
   * the rail. A tier is eligible when the card is wide enough **and** the viewport clears its floor
   * (only the rail has one). These are candidates, not the answer — which one wins is decided by the
   * claim below, because the widest that fits may already be spoken for by a sibling slot.
   */
  const candidates = useMemo<Box[]>(() => {
    if (available === null || viewportWidth === null) return [];
    const tiers: { src: string; width: number; height: number; minViewport: number }[] = [
      { src, width, height, minViewport: wideMinViewport },
    ];
    if (srcMid && widthMid && heightMid) {
      tiers.push({ src: srcMid, width: widthMid, height: heightMid, minViewport: 0 });
    }
    if (srcMobile) {
      tiers.push({ src: srcMobile, width: widthMobile, height: heightMobile, minViewport: 0 });
    }
    const boxes: Box[] = [];
    for (const tier of tiers) {
      if (available >= tier.width && viewportWidth >= tier.minViewport) {
        boxes.push({
          key: tier.src,
          src: withTags(tier.src, keywords),
          width: tier.width,
          height: tier.height,
        });
      }
    }
    return boxes;
  }, [
    available,
    viewportWidth,
    src,
    srcMid,
    srcMobile,
    keywords,
    width,
    height,
    widthMid,
    heightMid,
    widthMobile,
    heightMobile,
    wideMinViewport,
  ]);

  // Claim the widest free box once the slot is about to be seen, and release it when it unmounts or
  // re-measures. The effect body cannot run during render (the claim is shared with sibling slots),
  // and the claim only moves when the candidate list changes, so an iframe is never re-mounted on a
  // plain re-render — which would buy a second impression.
  useEffect(() => {
    if (!inRange) return;
    const token = owner.current;
    const picked =
      candidates.find((candidate) => claimZone(pathname, candidate.key, token)) ?? null;
    const skipped = picked === null && candidates.length > 0;
    setAssignment((previous) =>
      previous.box?.key === picked?.key && previous.skipped === skipped
        ? previous
        : { box: picked, skipped },
    );
    return () => releaseZones(token);
  }, [inRange, candidates, pathname]);

  const box = assignment.box;

  // Reserved before a frame exists, with the wide box clamped by the card, so choosing a zone cannot
  // move the page. With no servable box the card keeps a box's height rather than collapsing.
  const reserved = box ?? { width, height };

  return (
    <AdFrame placement={slot.location} provider={slot.provider} className={className}>
      <div
        ref={measurer}
        className="w-full min-w-0"
        {...(box ? {} : { "data-ad-empty": "true" })}
        {...(inRange && assignment.skipped ? { "data-ad-skipped": "duplicate-zone" } : {})}
      >
        <div
          className="overflow-hidden rounded-lg bg-background"
          style={{ width: reserved.width, height: reserved.height, maxWidth: "100%" }}
        >
          {box && inRange ? (
            <iframe
              src={box.src}
              width={box.width}
              height={box.height}
              loading="lazy"
              scrolling="no"
              frameBorder={0}
              title={`${t("ads.label")} — ${box.width}×${box.height}`}
              className="block max-w-full border-0"
            />
          ) : null}
        </div>
      </div>
    </AdFrame>
  );
}
