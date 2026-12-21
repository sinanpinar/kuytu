import { readFileSync } from "node:fs";
import { resolve } from "node:path";

/**
 * Legal configuration gate.
 *
 * Two different questions, deliberately answered with different exit codes:
 *
 * 1. **Is the published version the one the backend stores?** `LEGAL_DOCUMENTS.version` in
 *    `src/lib/legal/config.ts` must equal `DEFAULT_TERMS_VERSION` in
 *    `backend/crates/kuytu-api/src/service/registration.rs`. A drift means a stored acceptance
 *    names a document that was never published, so this **always** fails the build — it is green
 *    today and must stay green.
 * 2. **Has the operator filled the identity and the mailboxes?** While the answer is no, the pages
 *    still publish correctly: every clause that would need a value is omitted instead of printed as
 *    a placeholder. So this is only an error when `--require-complete` is passed, which is how a
 *    launch gate is switched on without painting every push red in the meantime.
 *
 *   node scripts/check-legal.mjs                     report (exit 1 only on a version drift)
 *   node scripts/check-legal.mjs --require-complete  also fail while a value is unset
 */
const ROOT = resolve(import.meta.dirname, "..");
const CONFIG = resolve(ROOT, "src", "lib", "legal", "operator.json");
const PAGES_CONFIG = resolve(ROOT, "src", "lib", "legal", "config.ts");
const BACKEND_REGISTRATION = resolve(
  ROOT,
  "..",
  "backend",
  "crates",
  "kuytu-api",
  "src",
  "service",
  "registration.rs",
);

const REQUIRE_COMPLETE = process.argv.includes("--require-complete");

const ENTITY_FIELDS = ["legalName", "registrationNumber", "jurisdiction", "governingLaw"];
const CONTACT_KEYS = ["support", "privacy", "legal", "dmca", "security"];

function fail(message) {
  console.error(message);
  process.exit(1);
}

/** Read the first capture group of `pattern`, or `null` when the file no longer matches. */
function extract(path, pattern) {
  let source;
  try {
    source = readFileSync(path, "utf8");
  } catch (cause) {
    fail(`Could not read ${path}: ${cause instanceof Error ? cause.message : cause}`);
  }
  const match = pattern.exec(source);
  return match?.[1] ?? null;
}

// ── 1. The two version constants must agree (ADR-079) ─────────────────────

const publishedVersion = extract(PAGES_CONFIG, /version:\s*"([^"]+)"/);
const backendVersion = extract(
  BACKEND_REGISTRATION,
  /DEFAULT_TERMS_VERSION:\s*&str\s*=\s*"([^"]+)"/,
);

if (!publishedVersion) {
  fail(`No \`version\` found in ${PAGES_CONFIG}; the pattern this gate looks for changed.`);
}
if (!backendVersion) {
  fail(
    `No \`DEFAULT_TERMS_VERSION\` found in ${BACKEND_REGISTRATION}; the pattern this gate looks ` +
      "for changed.",
  );
}
if (publishedVersion !== backendVersion) {
  fail(
    "The legal version and the backend default disagree:\n" +
      `  src/lib/legal/config.ts   -> ${publishedVersion}\n` +
      `  service/registration.rs   -> ${backendVersion}\n` +
      "A stored acceptance would name a document that was never published. Bump both in one commit.",
  );
}

// ── 2. Operator identity and channels ─────────────────────────────────────

let config;
try {
  config = JSON.parse(readFileSync(CONFIG, "utf8"));
} catch (cause) {
  fail(`Could not read ${CONFIG}: ${cause instanceof Error ? cause.message : cause}`);
}

const missing = [];
const invalid = [];

for (const field of ENTITY_FIELDS) {
  const value = config?.entity?.[field];
  if (typeof value !== "string" || value.trim() === "") missing.push(`entity.${field}`);
}

const address = config?.entity?.addressLines;
const addressLines = Array.isArray(address)
  ? address.filter((line) => typeof line === "string" && line.trim() !== "")
  : [];
if (addressLines.length === 0) missing.push("entity.addressLines");

for (const key of CONTACT_KEYS) {
  const email = config?.contacts?.[key]?.email;
  if (typeof email !== "string" || email.trim() === "") {
    missing.push(`contacts.${key}.email`);
    continue;
  }
  // A mistyped mailbox is worse than an absent one: it looks configured and bounces.
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim())) {
    invalid.push(`contacts.${key}.email -> ${email}`);
  }
}

if (invalid.length > 0) {
  console.error("Invalid values in src/lib/legal/operator.json:");
  for (const entry of invalid) console.error(`  x ${entry}`);
  process.exit(1);
}

console.log(`Legal version ${publishedVersion} matches the backend default.`);

if (missing.length === 0) {
  console.log("Legal configuration is complete.");
  process.exit(0);
}

// Unfilled is legal while the product is being built: the pages are truthful, they just say less.
console.log(`Legal configuration is incomplete (${missing.length} value(s) not set):`);
for (const entry of missing) console.log(`  - ${entry}`);
console.log("");
console.log("The published pages omit what depends on these values; nothing shows a placeholder.");

if (REQUIRE_COMPLETE) {
  console.error("");
  console.error("--require-complete was passed and the configuration is incomplete.");
  process.exit(1);
}
