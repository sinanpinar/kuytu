import { defineConfig, globalIgnores } from "eslint/config";
import nextVitals from "eslint-config-next/core-web-vitals";
import nextTs from "eslint-config-next/typescript";

const eslintConfig = defineConfig([
  ...nextVitals,
  ...nextTs,
  {
    files: ["src/**/*.{ts,tsx}"],
    rules: {
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_" }],
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              group: ["radix-ui", "radix-ui/*", "@radix-ui/*"],
              message: "base-nova is Base UI based: compose with the `render` prop (ADR-06).",
            },
            { group: ["@hugeicons/*"], message: "Icons come from lucide-react only (ADR-06)." },
          ],
        },
      ],
    },
  },
  {
    // Environment access has exactly one home; everything else imports from it.
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/lib/env.ts"],
    rules: {
      "no-restricted-properties": [
        "error",
        {
          object: "process",
          property: "env",
          message: "Read environment values through src/lib/env.ts.",
        },
      ],
    },
  },
  {
    // The proxy runs before the app module graph and may not import app modules, so it is the
    // one file allowed to read NODE_ENV directly.
    files: ["src/proxy.ts"],
    rules: { "no-restricted-properties": "off" },
  },
  {
    // Browser storage stays behind a helper so it can be faked in tests.
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/lib/storage/**"],
    rules: {
      "no-restricted-globals": [
        "error",
        { name: "localStorage", message: "Use src/lib/storage/ instead of localStorage directly." },
        {
          name: "sessionStorage",
          message: "Use src/lib/storage/ instead of sessionStorage directly.",
        },
      ],
    },
  },
  {
    // Raw HTML is allowed only for sanitized ad creatives and the JSON-LD block (ADRs 15/25).
    files: ["src/**/*.tsx"],
    ignores: ["src/components/ads/**", "src/components/seo/**"],
    rules: {
      "no-restricted-syntax": [
        "error",
        {
          selector: "JSXAttribute[name.name='dangerouslySetInnerHTML']",
          message:
            "Raw HTML is allowed only in src/components/ads (sanitized) and src/components/seo (JSON-LD).",
        },
      ],
    },
  },
  globalIgnores([
    // Default ignores of eslint-config-next:
    ".next/**",
    "out/**",
    "build/**",
    "next-env.d.ts",
    // Generated artefacts and tool output:
    "src/lib/api/types.ts",
    "coverage/**",
    "playwright-report/**",
    "test-results/**",
  ]),
]);

export default eslintConfig;
