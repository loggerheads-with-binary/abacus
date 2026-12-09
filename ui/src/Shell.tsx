import { ActionIcon, Burger, Group, Menu, Text, UnstyledButton } from "@mantine/core";
import { useDisclosure, useHotkeys, useLocalStorage, useMediaQuery } from "@mantine/hooks";
import { IconApi, IconBook, IconChartBar, IconChecklist, IconClockHour4, IconExternalLink, IconFlag, IconHistory, IconKey, IconLayoutDashboard, IconLogout, IconSearch, IconTool, IconUsersGroup, IconUser, IconUsers } from "@tabler/icons-react";
import { useMemo } from "react";
import { Outlet, useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "./auth";
import { CommandPalette } from "./components/CommandPalette";
import { Sidebar, type NavGroup } from "./components/kit/Sidebar";
import { ThemeToggle } from "./components/kit/ThemeToggle";
import { Brand } from "./components/ui";
import { UserAvatar } from "./components/UserAvatar";
import { config } from "./config";
import { useApprovals } from "./hooks";
import { useNs } from "./ns";

export default function Shell() {
  const [opened, { toggle, close }] = useDisclosure();
  const [searching, search] = useDisclosure();
  const { user, logout, isAdmin } = useAuth();
  const { ns, setNs, namespaces } = useNs();
  const nav = useNavigate();
  const loc = useLocation();
  const [collapsed, setCollapsed] = useLocalStorage({ key: "abacus-sidebar-collapsed", defaultValue: false, getInitialValueInEffect: false });
  const mobile = !!useMediaQuery("(max-width: 47.99em)");
  const pending = useApprovals("pending", 30_000).data?.length ?? 0;
  const p = user!.permissions;
  useHotkeys([["mod+K", () => (searching ? search.close() : search.open())]], []);

  const groups: NavGroup[] = [
    {
      title: "Build",
      items: [
        { to: "/overview", label: "Overview", icon: IconLayoutDashboard },
        { to: "/flags", label: "Flags", icon: IconFlag },
        { to: "/segments", label: "Segments", icon: IconUsersGroup },
      ],
    },
    {
      title: "Govern",
      items: [
        { to: "/approvals", label: "Approvals", icon: IconChecklist, badge: pending },
        { to: "/analytics", label: "Analytics", icon: IconChartBar },
        { to: "/audit", label: "Audit log", icon: IconHistory },
        ...(isAdmin ? [{ to: "/system", label: "System", icon: IconTool }] : []),
      ],
    },
    {
      title: "Access",
      items: [
        { to: "/keys", label: "API keys", icon: IconKey },
        { to: "/access-keys", label: "Access keys", icon: IconClockHour4 },
        ...(isAdmin || p.add_users || p.delete_users ? [{ to: "/users", label: "Users", icon: IconUsers }] : []),
      ],
    },
    { title: "Reference", items: [{ to: "/api-docs", label: "API reference", icon: IconApi }] },
  ];
  const pages = useMemo(() => [...groups.flatMap((g) => g.items.map((i) => ({ label: i.label, hint: "page", to: i.to, icon: i.icon }))), { label: "Account & passkeys", hint: "page", to: "/account", icon: IconUser }], [pending, isAdmin]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="ab-app">
      <Sidebar
        groups={groups}
        docsUrl={config.docsUrl}
        ns={ns}
        namespaces={namespaces}
        onNs={setNs}
        collapsed={collapsed}
        onToggle={() => setCollapsed((c) => !c)}
        drawerOpen={opened && mobile}
        onDrawerClose={close}
      />
      <div className="ab-col">
        <header className="ab-header">
          <Group gap="sm" wrap="nowrap">
            <Burger opened={opened} onClick={toggle} hiddenFrom="sm" size="sm" aria-label="Menu" />
            <Group hiddenFrom="sm">
              <Brand size={26} />
            </Group>
          </Group>
          <Group gap="xs" wrap="nowrap">
            <UnstyledButton onClick={search.open} aria-label="Search" className="ab-search" visibleFrom="xs">
              <Group justify="space-between" wrap="nowrap">
                <Group gap={8} wrap="nowrap">
                  <IconSearch size={15} opacity={0.7} />
                  <Text size="sm" c="dimmed">
                    Search…
                  </Text>
                </Group>
                <span className="ab-kbd">⌘K</span>
              </Group>
            </UnstyledButton>
            <ActionIcon variant="subtle" color="gray" size="lg" radius="md" hiddenFrom="xs" aria-label="Search" onClick={search.open}>
              <IconSearch size={18} />
            </ActionIcon>
            <ThemeToggle />
            <Menu position="bottom-end" width={220} shadow="md">
              <Menu.Target>
                <UnstyledButton aria-label="Account menu" className="ab-avatar-btn">
                  <UserAvatar user={user!} size="md" />
                </UnstyledButton>
              </Menu.Target>
              <Menu.Dropdown>
                <Menu.Label>
                  Signed in as <b>{user!.username}</b>
                </Menu.Label>
                <Menu.Item leftSection={<IconUser size={14} />} onClick={() => nav("/account")}>
                  Account & passkeys
                </Menu.Item>
                <Menu.Item leftSection={<IconBook size={14} />} rightSection={<IconExternalLink size={12} />} component="a" href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer">
                  Documentation
                </Menu.Item>
                <Menu.Divider />
                <Menu.Item color="red" leftSection={<IconLogout size={14} />} onClick={() => void logout()}>
                  Sign out
                </Menu.Item>
              </Menu.Dropdown>
            </Menu>
          </Group>
        </header>
        <main className="ab-main">
          <div key={loc.pathname} className="ab-page">
            <Outlet />
          </div>
        </main>
      </div>
      <CommandPalette opened={searching} onClose={search.close} pages={pages} />
    </div>
  );
}
