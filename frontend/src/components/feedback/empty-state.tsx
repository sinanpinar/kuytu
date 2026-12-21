import Link from "next/link";
import { InboxIcon } from "lucide-react";

import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";

type Props = {
  title: string;
  description: string;
  /** Optional single action, for example "Clear filters". */
  action?: { label: string; href: string };
};

/** Shared empty state: one icon, one explanation, at most one action. */
export function EmptyState({ title, description, action }: Props) {
  return (
    <Empty className="border border-dashed">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <InboxIcon aria-hidden="true" />
        </EmptyMedia>
        <EmptyTitle>{title}</EmptyTitle>
        <EmptyDescription>{description}</EmptyDescription>
      </EmptyHeader>
      {action ? (
        <EmptyContent>
          <Link
            href={action.href}
            className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
          >
            {action.label}
          </Link>
        </EmptyContent>
      ) : null}
    </Empty>
  );
}
