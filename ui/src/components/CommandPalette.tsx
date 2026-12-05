import { Group, Modal, ScrollArea, Text, TextInput, UnstyledButton } from "@mantine/core";
import { IconCornerDownLeft, IconFlag, IconSearch } from "@tabler/icons-react";
import type { Icon } from "@tabler/icons-react";
import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useFlags } from "../hooks";
import { useNs } from "../ns";

export interface PaletteItem {
  label: string;
  hint?: string;
  to: string;
  icon: Icon;
}

/** ⌘K / Ctrl+K: jump to any page or flag in the current namespace. */
export function CommandPalette({ opened, onClose, pages }: { opened: boolean; onClose: () => void; pages: PaletteItem[] }) {
  const nav = useNavigate();
  const { ns } = useNs();
  const flags = useFlags(ns);
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);

  const all = useMemo<PaletteItem[]>(
    () => [...pages, ...(flags.data ?? []).map((f) => ({ label: f.key, hint: `flag · ${ns}`, to: `/flags/${ns}/${f.key}`, icon: IconFlag }))],
    [pages, flags.data, ns],
  );
  const shown = useMemo(() => {
    const t = q.trim().toLowerCase();
    return (t ? all.filter((x) => x.label.toLowerCase().includes(t) || x.hint?.toLowerCase().includes(t)) : all).slice(0, 30);
  }, [all, q]);

  useEffect(() => setI(0), [q, opened]);
  useEffect(() => {
    if (!opened) setQ("");
  }, [opened]);

  const go = (it?: PaletteItem) => {
    if (!it) return;
    nav(it.to);
    onClose();
  };

  return (
    <Modal opened={opened} onClose={onClose} withCloseButton={false} padding={0} size="lg" yOffset="12vh" centered={false} aria-label="Search">
      <TextInput
        size="lg"
        variant="unstyled"
        px="md"
        py={6}
        placeholder="Jump to a page or flag…"
        leftSection={<IconSearch size={18} />}
        value={q}
        onChange={(e) => setQ(e.currentTarget.value)}
        data-autofocus
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") (e.preventDefault(), setI((v) => Math.min(v + 1, shown.length - 1)));
          else if (e.key === "ArrowUp") (e.preventDefault(), setI((v) => Math.max(v - 1, 0)));
          else if (e.key === "Enter") go(shown[i]);
        }}
        style={{ borderBottom: "1px solid var(--mantine-color-default-border)" }}
      />
      <ScrollArea.Autosize mah={360} p="xs">
        {shown.length === 0 && (
          <Text c="dimmed" ta="center" py="lg" size="sm">
            Nothing matches “{q}”.
          </Text>
        )}
        {shown.map((it, idx) => (
          <UnstyledButton
            key={it.to + it.label}
            w="100%"
            px="sm"
            py={8}
            onClick={() => go(it)}
            onMouseEnter={() => setI(idx)}
            style={{ borderRadius: 8, background: idx === i ? "color-mix(in srgb, var(--mantine-color-brand-6) 12%, transparent)" : undefined }}
          >
            <Group justify="space-between" wrap="nowrap">
              <Group gap="sm" wrap="nowrap">
                <it.icon size={18} stroke={1.6} />
                <Text size="sm" fw={500}>
                  {it.label}
                </Text>
              </Group>
              <Group gap={8} wrap="nowrap">
                {it.hint && (
                  <Text size="xs" c="dimmed">
                    {it.hint}
                  </Text>
                )}
                {idx === i && <IconCornerDownLeft size={14} opacity={0.5} />}
              </Group>
            </Group>
          </UnstyledButton>
        ))}
      </ScrollArea.Autosize>
    </Modal>
  );
}
