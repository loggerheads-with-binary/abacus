import { SegmentedControl, VisuallyHidden } from "@mantine/core";
import { IconLayoutGrid, IconList } from "@tabler/icons-react";

export type View = "grid" | "list";

/** Grid / list switch with icon-only segments (each has an accessible name). */
export function ViewToggle({ value, onChange }: { value: View; onChange: (v: View) => void }) {
  return (
    <SegmentedControl
      aria-label="View"
      value={value}
      onChange={(v) => onChange(v as View)}
      data={[
        { value: "grid", label: <><IconLayoutGrid size={16} aria-hidden /><VisuallyHidden>Grid view</VisuallyHidden></> },
        { value: "list", label: <><IconList size={16} aria-hidden /><VisuallyHidden>List view</VisuallyHidden></> },
      ]}
    />
  );
}
