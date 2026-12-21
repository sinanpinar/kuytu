"use client";

import * as React from "react";
import { cn } from "cn";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

export type SelectOption = {
  value: string;
  label: React.ReactNode;
  disabled?: boolean;
};

type Props = {
  options: SelectOption[];
  id?: string;
  /** Kept for native form submission: Base UI renders a matching hidden input. */
  name?: string;
  value?: string;
  defaultValue?: string;
  onChange?: (value: string) => void;
  placeholder?: React.ReactNode;
  disabled?: boolean;
  required?: boolean;
  /** Trigger classes; pass the classes of the sibling inputs so the control stays in step. */
  className?: string;
  /** Popup panel classes. */
  contentClassName?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean;
};

/**
 * A themed replacement for the native `<select>` picker. The popup is rendered by Base UI,
 * which supplies the listbox semantics, keyboard navigation, outside-click dismissal and the
 * flip-up positioning; an empty value is displayed through `placeholder` (used for "All").
 */
export function SelectField({
  options,
  id,
  name,
  value,
  defaultValue,
  onChange,
  placeholder,
  disabled,
  required,
  className,
  contentClassName,
  "aria-label": ariaLabel,
  "aria-labelledby": ariaLabelledBy,
  "aria-describedby": ariaDescribedBy,
  "aria-invalid": ariaInvalid,
}: Props) {
  return (
    <Select
      id={id}
      name={name}
      value={value}
      defaultValue={defaultValue}
      items={options}
      disabled={disabled}
      required={required}
      onValueChange={(next) => onChange?.(next == null ? "" : String(next))}
    >
      <SelectTrigger
        className={cn("w-full", className)}
        aria-label={ariaLabel}
        aria-labelledby={ariaLabelledBy}
        aria-describedby={ariaDescribedBy}
        aria-invalid={ariaInvalid}
      >
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent className={contentClassName}>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value} disabled={option.disabled}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
