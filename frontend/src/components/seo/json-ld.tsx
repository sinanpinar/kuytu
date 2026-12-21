import { headers } from "next/headers";

type Props = {
  data: Record<string, unknown>;
};

/**
 * JSON-LD block. The payload is serialised once and `<` is escaped so a title containing
 * `</script>` cannot break out. The request nonce is required by the CSP (scripts only run
 * with it).
 */
export async function JsonLd({ data }: Props) {
  const nonce = (await headers()).get("x-nonce") ?? undefined;
  const json = JSON.stringify(data).replace(/</g, "\\u003c");

  return (
    <script type="application/ld+json" nonce={nonce} dangerouslySetInnerHTML={{ __html: json }} />
  );
}
