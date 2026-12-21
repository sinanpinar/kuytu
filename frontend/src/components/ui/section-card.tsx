import type { ReactNode } from "react";

import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { cn } from "@/lib/utils";

type Props = {
  title?: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
  className?: string;
  contentClassName?: string;
};

/**
 * A titled surface. Pages compose these instead of hand-rolling `rounded-xl border` blocks, so
 * spacing, separators and action placement stay identical across the product.
 */
export function SectionCard({
  title,
  description,
  action,
  footer,
  children,
  className,
  contentClassName,
}: Props) {
  const hasHeader = Boolean(title || description || action);

  return (
    <Card className={className}>
      {hasHeader ? (
        <CardHeader className={cn(hasHeader && "border-b")}>
          {title ? (
            <CardTitle>
              <h2 className="font-heading text-base leading-snug font-medium group-data-[size=sm]/card:text-sm">
                {title}
              </h2>
            </CardTitle>
          ) : null}
          {description ? <CardDescription>{description}</CardDescription> : null}
          {action ? <CardAction>{action}</CardAction> : null}
        </CardHeader>
      ) : null}

      <CardContent className={cn(hasHeader && "pt-(--card-spacing)", contentClassName)}>
        {children}
      </CardContent>

      {footer ? <CardFooter>{footer}</CardFooter> : null}
    </Card>
  );
}
