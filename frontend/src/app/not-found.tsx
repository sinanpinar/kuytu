import { NotFoundBody } from "@/components/layout/not-found-body";

/**
 * A URL that matched no route at all renders here, outside the `(site)` group, so there is no
 * header or footer around it: it gets its own `main` landmark and the one action that leads back
 * into the catalogue (ADR-024).
 */
export default function RootNotFound() {
  return (
    <main id="main-content" className="flex min-h-dvh flex-col justify-center">
      <NotFoundBody />
    </main>
  );
}
