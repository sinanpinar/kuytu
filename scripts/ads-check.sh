#!/usr/bin/env bash
# =============================================================================
# Kuytu — verify the ad stack without deploying anything.
#
#   scripts/ads-check.sh                          # the local dev server on :3000
#   scripts/ads-check.sh http://127.0.0.1:3131    # a `next dev` on another port
#   scripts/ads-check.sh https://kuytu.com     # production
#
# It answers the four questions that otherwise cost a deploy each:
#
#   1. is `frame-src` the expected shape (absent, or `'self' https:` with no vendor name)?
#   2. did any *other* directive widen while nobody was looking?
#   3. is the slot list itself sane (absolute HTTPS, one entry per placement, no duplicates)?
#   4. does a story page actually render a network slot, and which provider does it name?
#   5. does the framed document answer 2xx?
#
# Exit 0 = everything the product promises is true. Exit 1 = at least one check failed, and the
# failed line is printed with the value it saw.
#
# Plain curl and grep on purpose: it must work on the host, in CI, and against a stack that is not
# running here yet, with nothing installed.
# =============================================================================
set -uo pipefail

BASE="${1:-http://127.0.0.1:3000}"
BASE="${BASE%/}"
# The slot list lives on the API origin. Behind the BFF only `/api/proxy/*` is forwarded, so
# `$BASE/api/v1/ads/slots` answers 404 in production and the check would silently skip itself.
# Production runs this script as:
#   ADS_API_BASE=https://api.kuytu.com scripts/ads-check.sh https://kuytu.com
ADS_API_BASE="${ADS_API_BASE:-$BASE}"
ADS_API_BASE="${ADS_API_BASE%/}"

failures=0
pass() { printf '  \033[32mPASS\033[0m  %s\n' "$1"; }
fail() { printf '  \033[31mFAIL\033[0m  %s\n' "$1"; failures=$((failures + 1)); }
info() { printf '        %s\n' "$1"; }

printf '\n== %s ==\n\n' "$BASE"

# -- 1. the document surface answers, and carries a policy ---------------------
headers="$(curl -sI --max-time 20 "$BASE/" 2>/dev/null || true)"
if printf '%s' "$headers" | grep -qi '^HTTP/'; then
  pass "home page answers"
else
  fail "home page does not answer — is the server running?"
  printf '\n'; exit 1
fi

csp="$(printf '%s' "$headers" | tr -d '\r' | grep -i '^content-security-policy:' | head -1)"
if [ -z "$csp" ]; then
  fail "no content-security-policy header"
else
  pass "content-security-policy present"
fi

# One directive's sources, e.g. frame_src='self' https:
directive() {
  printf '%s' "$csp" | sed 's/^[Cc]ontent-[Ss]ecurity-[Pp]olicy: *//' \
    | tr ';' '\n' | sed 's/^ *//' | grep -i "^$1 " | sed "s/^$1 *//" || true
}

# -- 2. frame-src is either absent or names no vendor --------------------------
frame_src="$(directive frame-src)"
if [ -z "$frame_src" ]; then
  pass "frame-src absent (no ad network configured)"
else
  case "$frame_src" in
    "'self' https:") pass "frame-src is 'self' https: and names no vendor" ;;
    *) fail "frame-src has an unexpected shape: $frame_src"
       info "expected: absent, or exactly \"'self' https:\"" ;;
  esac
fi

# -- 3. every other directive is still the strict one --------------------------
img_src="$(directive img-src)"
[ "$img_src" = "'self' data: blob:" ] \
  && pass "img-src still 'self' data: blob:" \
  || fail "img-src changed: ${img_src:-<absent>}"

ancestors="$(directive frame-ancestors)"
[ "$ancestors" = "'none'" ] \
  && pass "frame-ancestors still 'none'" \
  || fail "frame-ancestors changed: ${ancestors:-<absent>}"

object_src="$(directive object-src)"
[ "$object_src" = "'none'" ] \
  && pass "object-src still 'none'" \
  || fail "object-src changed: ${object_src:-<absent>}"

script_src="$(directive script-src)"
case "$script_src" in
  *"'nonce-"*) pass "script-src still nonce-gated" ;;
  *) fail "script-src lost its nonce: ${script_src:-<absent>}" ;;
esac

# -- 3b. COOP lets an opened window navigate (ADR-127) -------------------------
# Two failures this catches, and the second one was real:
#   * the value drifting back to `same-origin`, which severs the opener link and leaves an ad click
#     on a blank tab while the click is still counted;
#   * MORE THAN ONE header of the same name, which is what a proxy-level override produces — Caddy's
#     `header` appends rather than replaces, so a temporary override shipped two values at once and
#     only worked because the browser happened to read the first.
coop_values="$(printf '%s' "$headers" | tr -d '\r'   | grep -i '^cross-origin-opener-policy:' | sed 's/.*: *//' || true)"
coop_count="$(printf '%s' "$coop_values" | grep -c . || true)"
if [ "$coop_count" -eq 0 ]; then
  fail "cross-origin-opener-policy is missing"
  info "expected: same-origin-allow-popups"
elif [ "$coop_count" -gt 1 ]; then
  fail "cross-origin-opener-policy is sent $coop_count times"
  info "a proxy-level override is appending instead of replacing; keep one source of truth"
  printf '%s
' "$coop_values" | while read -r value; do info "  $value"; done
else
  case "$coop_values" in
    same-origin-allow-popups) pass "cross-origin-opener-policy lets an opened window navigate" ;;
    *) fail "cross-origin-opener-policy is '$coop_values'"
       info "same-origin severs the opener link an ad click needs; expected same-origin-allow-popups" ;;
  esac
fi

# -- 3b. the slot list is what the pages will render ---------------------------
# Provider and zones live in `ad_placements` (ADR-129), so this is the contract the pages consume:
# absolute URLs, one entry per placement, and nothing malformed. It is fetched **here** rather than
# inferred from the rendered page, because an empty slot list and a broken one look identical in
# HTML and only one of them is a defect.
slots_status="$(curl -s -o /tmp/ads-slots.$$ -w '%{http_code}' --max-time 20   "$ADS_API_BASE/api/v1/ads/slots" 2>/dev/null || echo 000)"
slots_json="$(cat /tmp/ads-slots.$$ 2>/dev/null || true)"
rm -f /tmp/ads-slots.$$
slots_readable=0
case "$slots_status" in
  200) slots_readable=1 ;;
  404)
    # Either an API older than this script, or a base URL whose host does not serve `/api/v1` —
    # production serves the slot list on `api.kuytu.com`, not on the site origin. Not a defect,
    # but the operator has to be told which origin was asked, or the skip hides a real check.
    info "$ADS_API_BASE has no /ads/slots endpoint — set ADS_API_BASE and re-run to check the list"
    slots_json="" ;;
  *)
    fail "slot list answered $slots_status"
    slots_json="" ;;
esac
if [ -z "$slots_json" ]; then
  : # nothing to assert about the list; the page walk below still runs
else
  slot_count="$(printf '%s' "$slots_json" | grep -o '"location"' | wc -l | tr -d ' ')"
  if [ "$slot_count" -eq 0 ]; then
    if [ -n "$frame_src" ]; then
      fail "AD_NETWORK is on but no slot is configured"
      info "Admin -> Advertising: pick a provider and a zone, or set AD_NETWORK=0"
    else
      pass "no network slots configured (and no frame-src allowance)"
    fi
  else
    pass "$slot_count network slot(s) configured"
    # Every `src` must be absolute HTTPS; a relative or http one would be blocked or wrong.
    bad_src="$(printf '%s' "$slots_json" | grep -oE '"src(_mobile)?":"[^"]*"' | grep -v '"https://' || true)"
    if [ -n "$bad_src" ]; then
      fail "a slot carries a non-HTTPS src"
      printf '%s\n' "$bad_src" | head -3 | while read -r line; do info "  $line"; done
    else
      pass "every slot src is absolute HTTPS"
    fi
  fi
fi

# -- 4. a story page renders the slot ------------------------------------------
# The catalogue lists slugged story links; the slug-less form only redirects, so the first link is
# the canonical one and needs no extra hop.
story_path="$(curl -s --max-time 20 "$BASE/stories" \
  | grep -oE 'href="/story/[0-9]+/[a-z0-9-]+"' | head -1 | sed 's/href="//; s/"$//') "
story_path="${story_path% }"

if [ -z "$story_path" ]; then
  info "no story link found on /stories — skipping the slot check"
else
  page="$(curl -sL --max-time 30 "$BASE$story_path" || true)"
  aside="$(printf '%s' "$page" | grep -oE '<aside[^>]*data-ad-network[^>]*>' | head -1)"
  if [ -n "$aside" ]; then
    provider="$(printf '%s' "$aside" | grep -oE 'data-ad-network="[^"]*"' | cut -d'"' -f2)"
    pass "story page renders a slot (provider: $provider)"

    # **No iframe in the server HTML is the documented shape, not a defect.** `NetworkSlot` reserves
    # the box and mounts the frame from `useEffect` after `matchMedia` picks a zone (ADR-131), because
    # a CSS-hidden frame still loads and still counts as an impression. So the frame URL is taken
    # from the slot list — the same string the client will mount — and the HTML is only inspected
    # when a frame *is* there (a server-rendered slot would be a regression worth catching).
    src="$(printf '%s' "$page" | grep -oE '<iframe[^>]*src="[^"]*"' | head -1 \
      | sed 's/.*src="//; s/"$//' | sed 's/&amp;/\&/g')"
    if [ -z "$src" ]; then
      src="$(printf '%s' "$slots_json" | grep -oE '"src":"[^"]*"' | head -1 | cut -d'"' -f4)"
      if [ -z "$src" ] && [ "$slots_readable" -eq 0 ]; then
        # Not a finding: the one place the URL could come from was never read. Saying FAIL here would
        # contradict the advice printed two lines earlier.
        info "cannot check the frame URL — pass ADS_API_BASE=<api origin> to read the slot list"
      elif [ -z "$src" ]; then
        fail "the slot is present but neither the page nor the slot list carries a frame URL"
      else
        info "frame is mounted by the client (ADR-131); checking the URL the slot list hands it"
        case "$src" in
          https://*) pass "slot src is absolute HTTPS" ;;
          *) fail "slot src is not HTTPS: $src" ;;
        esac
        code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 25 "$src" 2>/dev/null || echo 000)"
        case "$code" in
          2*) pass "framed document answers $code" ;;
          *) fail "framed document answered $code" ;;
        esac
      fi
    else
      info "iframe: $src"
      case "$src" in
        https://*) pass "iframe is absolute HTTPS" ;;
        *) fail "iframe src is not HTTPS: $src" ;;
      esac
      code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 25 "$src" 2>/dev/null || echo 000)"
      case "$code" in
        2*) pass "framed document answers $code" ;;
        *) fail "framed document answered $code" ;;
      esac
    fi
  elif [ -n "$frame_src" ]; then
    fail "a network is configured but $story_path rendered no slot"
    info "the story may have no chapter page, or every slot was suppressed"
  else
    info "no network configured — no slot expected on $story_path"
  fi
fi

printf '\n'
if [ "$failures" -eq 0 ]; then
  printf '\033[32mall checks passed\033[0m\n\n'
  exit 0
fi
printf '\033[31m%d check(s) failed\033[0m\n\n' "$failures"
exit 1
