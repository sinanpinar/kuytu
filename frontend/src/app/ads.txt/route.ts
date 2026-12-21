import { connection } from "next/server";

import { env } from "@/lib/env";

/**
 * `/ads.txt` — the authorized-digital-sellers file a buyer's crawler reads before bidding.
 *
 * A route rather than a file in `public/` because the publisher id is configuration, not source: it
 * differs between the staging and production accounts, and a wrong id is worse than no file (it
 * authorizes a stranger to sell our inventory). `ADS_TXT_PUBLISHER_ID` is read at request time, so a
 * change needs a container restart, not a rebuild.
 *
 * **No placeholder record.** When the id is absent the file answers `200` with a comment only. A line
 * like `exoclick.com, TODO, DIRECT` would parse as a real authorisation and is a worse outcome than
 * an empty file — the file's whole job is to be trustworthy.
 *
 * Cached for an hour: crawlers re-read it rarely, and a stale record for an hour is harmless.
 */
export async function GET(): Promise<Response> {
  // Read per request, not at build time: `ADS_TXT_PUBLISHER_ID` is a container environment value and
  // a prerendered file would freeze whatever was set during the image build. (`connection()` is how
  // this project opts out of prerendering — the `cacheComponents` flag refuses `dynamic`.)
  await connection();
  const publisherId = (env.ADS_TXT_PUBLISHER_ID ?? "").trim();
  const lines = [
    "# ads.txt — kuytu.com",
    "# Managed by the platform; the publisher id is an environment value.",
  ];
  if (/^[A-Za-z0-9_-]+$/.test(publisherId)) {
    lines.push(`exoclick.com, ${publisherId}, DIRECT`);
  } else {
    lines.push("# No publisher id configured (ADS_TXT_PUBLISHER_ID is unset).");
  }
  return new Response(`${lines.join("\n")}\n`, {
    status: 200,
    headers: {
      "content-type": "text/plain; charset=utf-8",
      "cache-control": "public, max-age=3600",
    },
  });
}
