import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";

/**
 * Core controls: buttons, badges, card, inputs and tabs. This gallery is how a registry
 * component or token change is judged before it reaches a real screen.
 */
export function ComponentGallery() {
  return (
    <section className="flex flex-col gap-(--density-stack)">
      <h2 className="font-heading text-lg font-medium tracking-tight">
        {t("devUi.sections.components")}
      </h2>

      <div className="flex flex-wrap items-center gap-(--density-gap)">
        <Button>{t("devUi.sample.buttonPrimary")}</Button>
        <Button variant="secondary">{t("devUi.sample.buttonSecondary")}</Button>
        <Button variant="outline">{t("devUi.sample.buttonOutline")}</Button>
        <Button variant="ghost">{t("devUi.sample.buttonGhost")}</Button>
        <Button variant="destructive">{t("devUi.sample.buttonDestructive")}</Button>
        <Button variant="link">{t("devUi.sample.buttonGhost")}</Button>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <Badge>{t("devUi.sample.statuses.published")}</Badge>
        <Badge variant="secondary">{t("devUi.sample.statuses.pending")}</Badge>
        <Badge variant="outline">{t("devUi.sample.statuses.draft")}</Badge>
        <Badge variant="destructive">{t("devUi.sample.statuses.rejected")}</Badge>
        <Badge variant="outline" className="text-coin">
          {t("devUi.sample.priceValue")}
        </Badge>
      </div>

      <div className="grid gap-(--density-gap) md:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>{t("devUi.sample.storyTitle")}</CardTitle>
            <CardDescription>{t("devUi.sample.storyMeta")}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-(--density-gap)">
            <p className="text-sm text-muted-foreground">{t("devUi.sample.paragraph")}</p>
            <Separator />
            <div className="flex items-center justify-between text-sm">
              <span className="text-muted-foreground">{t("devUi.sample.priceLabel")}</span>
              <span className="font-medium text-coin">{t("devUi.sample.priceValue")}</span>
            </div>
          </CardContent>
        </Card>

        <div className="flex flex-col gap-(--density-stack)">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="dev-ui-title">{t("devUi.sample.inputLabel")}</Label>
            <Input id="dev-ui-title" placeholder={t("devUi.sample.inputPlaceholder")} />
          </div>

          <Tabs defaultValue="overview">
            <TabsList>
              <TabsTrigger value="overview">{t("devUi.sample.tabOne")}</TabsTrigger>
              <TabsTrigger value="chapters">{t("devUi.sample.tabTwo")}</TabsTrigger>
              <TabsTrigger value="comments">{t("devUi.sample.tabThree")}</TabsTrigger>
            </TabsList>
            <TabsContent value="overview" className="pt-2 text-sm text-muted-foreground">
              {t("devUi.sample.paragraph")}
            </TabsContent>
            <TabsContent value="chapters" className="pt-2 text-sm text-muted-foreground">
              {t("devUi.sample.storyMeta")}
            </TabsContent>
            <TabsContent value="comments" className="pt-2 text-sm text-muted-foreground">
              {t("devUi.sample.statuses.pending")}
            </TabsContent>
          </Tabs>
        </div>
      </div>
    </section>
  );
}
