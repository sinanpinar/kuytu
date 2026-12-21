"use client";

import { useId, useRef, type ClipboardEvent, type KeyboardEvent } from "react";

import { cn } from "@/lib/utils";

type Props = {
  /** The current digits (never longer than `length`). */
  value: string;
  /** Called with the full value once a digit changes; the parent owns the state. */
  onChange: (value: string) => void;
  /** Called when the last box is filled, so the form can submit without an extra click. */
  onComplete?: (value: string) => void;
  /** Marks every box as invalid (wrong or expired code). */
  invalid?: boolean;
  disabled?: boolean;
  length?: number;
  /** Id of the element that explains the field, for screen readers. */
  "aria-describedby"?: string;
};

const DIGITS = /^\d+$/;

/**
 * A six-box one-time-code field.
 *
 * The boxes are decorative: one transparent native input covers them, so paste, browser OTP
 * autofill (`autoComplete="one-time-code"`), the numeric mobile keyboard and password managers
 * all work without custom plumbing. Rendering six `<input>`s would break every one of those.
 */
export function CodeInput({
  value,
  onChange,
  onComplete,
  invalid = false,
  disabled = false,
  length = 6,
  "aria-describedby": describedBy,
}: Props) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const digits = Array.from({ length }, (_, index) => value[index] ?? "");
  const activeIndex = Math.min(value.length, length - 1);

  function commit(next: string) {
    if (!DIGITS.test(next)) return;
    const trimmed = next.slice(0, length);
    onChange(trimmed);
    if (trimmed.length === length) onComplete?.(trimmed);
  }

  function handlePaste(event: ClipboardEvent<HTMLInputElement>) {
    const pasted = event.clipboardData.getData("text").replace(/\s+/g, "");
    if (!pasted) return;
    event.preventDefault();
    commit(pasted);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    // Let Tab escape the field; every other key edits the value through onChange.
    if (event.key === "Tab" || event.key === "Enter") return;
    if (event.key === "Backspace" && value.length === 0) event.preventDefault();
  }

  return (
    <div
      className="relative flex justify-between gap-2"
      onClick={() => inputRef.current?.focus()}
      role="presentation"
    >
      <input
        ref={inputRef}
        id={id}
        type="text"
        inputMode="numeric"
        pattern="[0-9]*"
        autoComplete="one-time-code"
        // A single native field keeps paste/autofill working; it sits invisibly over the boxes.
        aria-label="Verification code"
        aria-invalid={invalid}
        aria-describedby={describedBy}
        value={value}
        maxLength={length}
        disabled={disabled}
        onChange={(event) => commit(event.target.value.replace(/\s+/g, ""))}
        onPaste={handlePaste}
        onKeyDown={handleKeyDown}
        className="absolute inset-0 z-10 h-full w-full cursor-text bg-transparent text-transparent caret-transparent opacity-0 outline-none"
      />

      {digits.map((digit, index) => (
        <span
          key={index}
          aria-hidden="true"
          className={cn(
            "flex h-14 min-w-0 flex-1 items-center justify-center rounded-lg border border-input bg-transparent",
            "font-heading text-2xl font-semibold tabular-nums transition-colors",
            digit ? "border-border bg-muted/40 text-foreground" : "text-muted-foreground",
            !disabled && index === activeIndex && "border-ring ring-3 ring-ring/50",
            invalid &&
              "border-destructive bg-destructive/5 ring-3 ring-destructive/20 text-destructive",
            disabled && "opacity-60",
          )}
        >
          {digit || (index === activeIndex && !disabled ? <Caret /> : "")}
        </span>
      ))}
    </div>
  );
}

/** A blinking caret in the active box, so the empty field still looks focusable. */
function Caret() {
  return (
    <span className="animate-pulse text-2xl leading-none text-ring" aria-hidden="true">
      |
    </span>
  );
}
