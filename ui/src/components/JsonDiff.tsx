import { Badge, Group, SimpleGrid, Text } from "@mantine/core";
import { Differ, Viewer } from "json-diff-kit";
import { useMemo } from "react";

const differ = new Differ({ showModifications: true, arrayDiffMethod: "lcs" });

/** Side-by-side JSON diff of before and after. Added, removed and modified lines are coloured and labelled. */
export function JsonDiff({ before, after, leftLabel = "Before", rightLabel = "After" }: { before: unknown; after: unknown; leftLabel?: string; rightLabel?: string }) {
  // a missing side diffs as an empty object, so every line of the other side shows as added or removed
  const diff = useMemo(() => differ.diff(before ?? {}, after ?? {}), [before, after]);
  return (
    <>
      <Group gap="xs" mb="xs">
        <Badge color="teal" variant="light">Added</Badge>
        <Badge color="red" variant="light">Removed</Badge>
        <Badge color="yellow" variant="light">Modified</Badge>
      </Group>
      <SimpleGrid cols={2} mb={4}>
        <Text size="xs" c="dimmed">{leftLabel}</Text>
        <Text size="xs" c="dimmed">{rightLabel}</Text>
      </SimpleGrid>
      <Viewer diff={diff} indent={2} lineNumbers highlightInlineDiff />
    </>
  );
}
