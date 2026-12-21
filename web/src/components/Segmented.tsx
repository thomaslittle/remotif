import type { ReactNode } from 'react';
import { ToggleGroup, ToggleGroupItem } from './ui/toggle-group';

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
}

/**
 * A single-choice segmented control. This is Radix's ToggleGroup (the shadcn
 * primitive) wearing the app's existing `.segmented` / `.segment` skin.
 */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: T;
  options: Array<SegmentOption<T>>;
  onChange: (value: T) => void;
  ariaLabel: string;
}) {
  return (
    <ToggleGroup
      type="single"
      value={value}
      onValueChange={(next) => {
        if (next) onChange(next as T);
      }}
      aria-label={ariaLabel}
      className="segmented"
    >
      {options.map((option) => (
        <ToggleGroupItem key={option.value} value={option.value} className="segment">
          {option.icon}
          <span>{option.label}</span>
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  );
}
