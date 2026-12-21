"use client";

import { Toaster as SonnerToaster } from "@/components/ui/sonner";

/**
 * Single mount point for toasts. Positioned above the mobile tab bar so a toast never covers
 * navigation.
 */
export function Toaster() {
  return <SonnerToaster closeButton position="bottom-center" className="mb-16 md:mb-0" />;
}
