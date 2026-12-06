import { Group, Pagination, Select, Text } from "@mantine/core";
import type { Paged } from "../../types";

interface Props {
  data?: Paged<unknown>;
  page: number;
  onPage: (p: number) => void;
  /** Called when the reader picks another page size; omit to hide the picker. */
  onPerPage?: (n: number) => void;
  perPage: number;
  noun?: string;
}

const SIZES = ["10", "25", "50", "100"];

/** Numbered pagination with a "Showing x–y of n" caption. Renders nothing for an empty list. */
export function Pager({ data, page, onPage, perPage, onPerPage, noun = "results" }: Props) {
  if (!data || data.total === 0) return null;
  const from = (data.page - 1) * data.per_page + 1;
  const to = Math.min(data.total, data.page * data.per_page);
  return (
    <Group justify="space-between" gap="md" wrap="wrap" className="ab-pager">
      <Text size="sm" c="dimmed" aria-live="polite">
        Showing {from.toLocaleString()}–{to.toLocaleString()} of {data.total.toLocaleString()} {noun}
      </Text>
      <Group gap="md" wrap="wrap">
        {onPerPage && (
          <Select
            w={110}
            size="xs"
            aria-label="Rows per page"
            allowDeselect={false}
            data={SIZES.map((v) => ({ value: v, label: `${v} / page` }))}
            value={String(perPage)}
            onChange={(v) => v && onPerPage(Number(v))}
          />
        )}
        {data.pages > 1 && <Pagination total={data.pages} value={page} onChange={onPage} siblings={1} boundaries={1} size="sm" getControlProps={(c) => ({ "aria-label": c === "previous" ? "Previous page" : c === "next" ? "Next page" : c === "first" ? "First page" : "Last page" })} />}
      </Group>
    </Group>
  );
}
