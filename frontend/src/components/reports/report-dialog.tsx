"use client";

import { FlagIcon } from "lucide-react";
import { useState } from "react";

import { ContentReportForm, ErrorReportForm } from "@/components/reports/report-forms";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";

type Props = {
  storyId: number;
  chapterId: number;
  signedIn: boolean;
  loginHref: string;
};

/** Content and error reports for the open chapter; both are authenticated POSTs. */
export function ReportDialog({ storyId, chapterId, signedIn, loginHref }: Props) {
  const [open, setOpen] = useState(false);

  if (!signedIn) {
    return (
      <Button
        variant="ghost"
        size="sm"
        aria-label={t("reports.signIn")}
        render={<a href={loginHref} />}
      >
        <FlagIcon aria-hidden="true" />
        <span className="hidden sm:inline">{t("reports.signIn")}</span>
      </Button>
    );
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger
        render={
          <Button variant="ghost" size="sm" aria-label={t("reports.menu")}>
            <FlagIcon aria-hidden="true" />
            <span className="hidden sm:inline">{t("reports.menu")}</span>
          </Button>
        }
      />
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("reports.menu")}</DialogTitle>
          <DialogDescription>{t("reports.dialogDescription")}</DialogDescription>
        </DialogHeader>

        <Tabs defaultValue="content">
          <TabsList>
            <TabsTrigger value="content">{t("reports.content")}</TabsTrigger>
            <TabsTrigger value="error">{t("reports.error")}</TabsTrigger>
          </TabsList>
          <TabsContent value="content" className="pt-4">
            <ContentReportForm chapterId={chapterId} onDone={() => setOpen(false)} />
          </TabsContent>
          <TabsContent value="error" className="pt-4">
            <ErrorReportForm
              storyId={storyId}
              chapterId={chapterId}
              onDone={() => setOpen(false)}
            />
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}
