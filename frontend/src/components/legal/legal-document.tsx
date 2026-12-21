import Link from "next/link";
import { Fragment } from "react";

import type { LegalBlock, LegalDocument, LegalText } from "@/lib/legal/types";
import { cn } from "@/lib/utils";

/**
 * One inline run of text.
 *
 * A `mailto:` target is a plain anchor, anything else is a Next.js link, so a legal document can
 * point at another page without a full reload and at a mailbox without a client-side route.
 */
function InlineText({ value }: { value: LegalText }) {
  if (typeof value === "string") return <>{value}</>;

  return (
    <>
      {value.map((part, index) =>
        typeof part === "string" ? (
          <Fragment key={index}>{part}</Fragment>
        ) : part.link.href.startsWith("mailto:") ? (
          <a
            key={index}
            href={part.link.href}
            className="text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {part.link.text}
          </a>
        ) : (
          <Link
            key={index}
            href={part.link.href}
            className="text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {part.link.text}
          </Link>
        ),
      )}
    </>
  );
}

/** A long-form paragraph. `leading-relaxed` is the whole typography system here. */
function Block({ block }: { block: LegalBlock }) {
  switch (block.kind) {
    case "paragraph":
      return (
        <p className="text-sm leading-relaxed text-foreground/90 sm:text-base">
          <InlineText value={block.text} />
        </p>
      );

    case "list": {
      const items = block.items.map((item, index) => (
        <li key={index} className="pl-1">
          <InlineText value={item} />
        </li>
      ));
      const className =
        "flex flex-col gap-2 text-sm leading-relaxed text-foreground/90 sm:text-base";

      return block.ordered ? (
        <ol className={cn(className, "list-decimal pl-5 marker:text-muted-foreground")}>{items}</ol>
      ) : (
        <ul className={cn(className, "list-disc pl-5 marker:text-muted-foreground")}>{items}</ul>
      );
    }

    case "table":
      // A table is the densest block in a legal page, so it scrolls on its own instead of
      // widening the document on a phone.
      return (
        <div className="-mx-1 overflow-x-auto px-1">
          <table className="w-full min-w-md border-collapse text-left text-sm">
            <caption className="pb-2 text-left text-xs font-medium tracking-wide text-muted-foreground uppercase">
              {block.caption}
            </caption>
            <thead>
              <tr>
                {block.head.map((cell, index) => (
                  <th
                    key={index}
                    scope="col"
                    className="border-b border-border py-2 pr-4 align-top font-medium text-foreground"
                  >
                    {cell}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, rowIndex) => (
                <tr key={rowIndex}>
                  {row.map((cell, cellIndex) => (
                    <td
                      key={cellIndex}
                      className="border-b border-border/60 py-2 pr-4 align-top text-muted-foreground"
                    >
                      <InlineText value={cell} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );

    case "notice":
      return (
        <aside
          className={cn(
            "rounded-lg border px-4 py-3",
            block.tone === "warning"
              ? "border-destructive/40 bg-destructive/5"
              : "border-border bg-muted/30",
          )}
        >
          <p
            className={cn(
              "text-sm font-medium",
              block.tone === "warning" ? "text-destructive" : "text-foreground",
            )}
          >
            {block.title}
          </p>
          <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
            <InlineText value={block.text} />
          </p>
        </aside>
      );
  }
}

/**
 * The document body.
 *
 * `scroll-mt-24` keeps an anchored heading clear of the sticky header, which is what makes the
 * table of contents usable rather than merely presentable.
 */
export function LegalDocumentView({ document }: { document: LegalDocument }) {
  return (
    <article className="flex flex-col gap-(--density-section)">
      {document.map((section) => (
        <section key={section.id} id={section.id} className="flex scroll-mt-24 flex-col gap-3">
          <h2 className="font-heading text-lg font-semibold tracking-tight text-foreground">
            {section.heading}
          </h2>
          {section.blocks.map((block, index) => (
            <Block key={index} block={block} />
          ))}
        </section>
      ))}
    </article>
  );
}
