import { ChevronDownIcon } from "lucide-react";

import { buttonVariants } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { ToastDemo } from "@/features/dev-ui/toast-demo";
import { t } from "@/lib/i18n";

/** Overlay components. Base UI composes with the `render` prop, never Radix `asChild`. */
export function OverlayGallery() {
  return (
    <section className="flex flex-col gap-(--density-stack)">
      <div className="flex flex-wrap items-center gap-(--density-gap)">
        <Sheet>
          <SheetTrigger className={buttonVariants({ variant: "outline" })}>
            {t("devUi.sample.sheetTitle")}
          </SheetTrigger>
          <SheetContent side="right">
            <SheetHeader>
              <SheetTitle>{t("devUi.sample.sheetTitle")}</SheetTitle>
              <SheetDescription>{t("devUi.sample.sheetDescription")}</SheetDescription>
            </SheetHeader>
            <div className="px-4 text-sm text-muted-foreground">{t("devUi.sample.paragraph")}</div>
            <SheetFooter>
              <span className="text-xs text-muted-foreground">{t("devUi.sample.storyMeta")}</span>
            </SheetFooter>
          </SheetContent>
        </Sheet>

        <DropdownMenu>
          <DropdownMenuTrigger
            className={buttonVariants({ variant: "outline" })}
            aria-label={t("devUi.sample.triggerOpenMenu")}
          >
            {t("devUi.sample.triggerOpenMenu")}
            <ChevronDownIcon aria-hidden="true" className="size-4" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start">
            <DropdownMenuLabel>{t("devUi.sample.storyTitle")}</DropdownMenuLabel>
            <DropdownMenuItem>{t("devUi.sample.menuItemOne")}</DropdownMenuItem>
            <DropdownMenuItem>{t("devUi.sample.menuItemTwo")}</DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive">
              {t("devUi.sample.buttonDestructive")}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>

        <Tooltip>
          <TooltipTrigger className={buttonVariants({ variant: "ghost" })}>
            {t("devUi.sample.tooltipTrigger")}
          </TooltipTrigger>
          <TooltipContent>{t("devUi.sample.tooltipBody")}</TooltipContent>
        </Tooltip>

        <ToastDemo />
      </div>
    </section>
  );
}
