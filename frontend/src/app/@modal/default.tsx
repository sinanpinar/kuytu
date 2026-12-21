/**
 * Default for the `@modal` slot: no auth route is intercepted, so every other page renders
 * without a dialog. A slot without a `default.tsx` fails on a hard navigation (ADR-022).
 */
export default function ModalDefault() {
  return null;
}
