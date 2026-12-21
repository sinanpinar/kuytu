import createClient from "openapi-fetch";

import type { paths } from "@/lib/api/types";

/**
 * Browser API client. It never talks to the backend directly: everything goes through the
 * same-origin BFF tunnel, which attaches the Bearer token from the httpOnly cookie.
 */
export const browserApi = createClient<paths>({
  baseUrl: "/api/proxy",
  credentials: "same-origin",
  headers: { accept: "application/json" },
});
