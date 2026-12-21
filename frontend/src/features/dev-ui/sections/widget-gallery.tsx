import { BookmarkIcon } from "lucide-react";

import {
  Avatar,
  AvatarBadge,
  AvatarFallback,
  AvatarGroup,
  AvatarGroupCount,
} from "@/components/ui/avatar";
import { ProgressDemo } from "@/features/dev-ui/progress-demo";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Toggle } from "@/components/ui/toggle";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";

/** Small standalone widgets: avatars, progress, toggles and a scroll area. */
export function WidgetGallery() {
  return (
    <section className="flex flex-col gap-(--density-stack)">
      <div className="flex flex-wrap items-center gap-(--density-gap)">
        <Avatar>
          <AvatarFallback>{t("devUi.sample.avatarInitials")}</AvatarFallback>
          <AvatarBadge />
        </Avatar>
        <Avatar size="lg">
          <AvatarFallback>{t("devUi.sample.avatarInitials")}</AvatarFallback>
        </Avatar>
        <AvatarGroup>
          <Avatar size="sm">
            <AvatarFallback>AA</AvatarFallback>
          </Avatar>
          <Avatar size="sm">
            <AvatarFallback>BB</AvatarFallback>
          </Avatar>
          <AvatarGroupCount>+3</AvatarGroupCount>
        </AvatarGroup>
      </div>

      <ProgressDemo />

      <div className="flex flex-wrap items-center gap-(--density-gap)">
        <Toggle aria-label={t("devUi.sample.statuses.draft")}>
          <BookmarkIcon aria-hidden="true" />
        </Toggle>
        <ToggleGroup defaultValue={["list"]}>
          <ToggleGroupItem value="list">{t("devUi.sample.tabOne")}</ToggleGroupItem>
          <ToggleGroupItem value="grid">{t("devUi.sample.tabTwo")}</ToggleGroupItem>
        </ToggleGroup>
      </div>

      <ScrollArea className="h-28 rounded-md border border-border">
        <div className="flex flex-col gap-2 p-3 text-sm text-muted-foreground">
          <p>{t("devUi.sample.scrollBody")}</p>
          <p>{t("devUi.sample.paragraph")}</p>
          <p>{t("devUi.sample.scrollBody")}</p>
          <p>{t("devUi.sample.paragraph")}</p>
        </div>
      </ScrollArea>
    </section>
  );
}
