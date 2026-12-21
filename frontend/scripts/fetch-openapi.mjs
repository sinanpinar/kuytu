import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

const BASE_URL = process.env.API_BASE_URL;
if (!BASE_URL) {
  console.error("API_BASE_URL is not set. Copy frontend/.env.example to frontend/.env.");
  process.exit(1);
}
const SPEC_URL = `${BASE_URL}/openapi.json`;
const OUTPUT = resolve(import.meta.dirname, "..", "openapi", "openapi.json");

const response = await fetch(SPEC_URL).catch((cause) => {
  console.error(`Could not reach ${SPEC_URL}.`);
  console.error("Is the backend running? Check `docker compose ps` (api must be healthy).");
  console.error(cause instanceof Error ? cause.message : String(cause));
  process.exit(1);
});

if (!response.ok) {
  console.error(`${SPEC_URL} answered ${response.status}.`);
  console.error("The backend disables /openapi.json when docs are off; check APP_ENV.");
  process.exit(1);
}

const spec = await response.json();

mkdirSync(dirname(OUTPUT), { recursive: true });
writeFileSync(OUTPUT, `${JSON.stringify(spec, null, 2)}\n`, "utf8");

if (!existsSync(OUTPUT)) {
  console.error(`Snapshot was not written to ${OUTPUT}.`);
  process.exit(1);
}

const pathCount = Object.keys(spec.paths ?? {}).length;
console.log(`Saved ${pathCount} paths from ${SPEC_URL} to openapi/openapi.json`);
