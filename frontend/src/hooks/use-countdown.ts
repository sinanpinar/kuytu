"use client";

import { useCallback, useEffect, useState } from "react";

type Countdown = {
  seconds: number;
  active: boolean;
  start: (value: number | undefined) => void;
};

/** Second-by-second countdown for rate-limit feedback (`Retry-After`). */
export function useCountdown(): Countdown {
  const [seconds, setSeconds] = useState(0);

  useEffect(() => {
    if (seconds <= 0) return;
    const timer = window.setTimeout(() => setSeconds((value) => Math.max(0, value - 1)), 1000);
    return () => window.clearTimeout(timer);
  }, [seconds]);

  const start = useCallback((value: number | undefined) => {
    if (value && value > 0) setSeconds(Math.ceil(value));
  }, []);

  return { seconds, active: seconds > 0, start };
}
