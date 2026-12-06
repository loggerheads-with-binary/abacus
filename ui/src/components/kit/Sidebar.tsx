import { ActionIcon, Drawer, Menu, Select, Tooltip, VisuallyHidden } from "@mantine/core";
import { IconBook, IconChevronsLeft, IconChevronsRight, IconExternalLink, IconFolder } from "@tabler/icons-react";
import type { Icon } from "@tabler/icons-react";
import { NavLink, useLocation } from "react-router-dom";
import { Brand } from "../ui";

export interface NavItem {
  to: string;
  label: string;
  icon: Icon;
  badge?: number;
}
export interface NavGroup {
  title: string;
  items: NavItem[];
}
interface Props {
  groups: NavGroup[];
  docsUrl: string;
  ns: string;
  namespaces: string[];
  onNs: (ns: string) => void;
  collapsed: boolean;
  onToggle: () => void;
  /** mobile drawer */
  drawerOpen: boolean;
  onDrawerClose: () => void;
}

/** Wraps children in a right-hand tooltip only while the sidebar is icon-only. */
function Tip({ on, label, children }: { on: boolean; label: string; children: React.ReactElement }) {
  return on ? (
    <Tooltip label={label} position="right" offset={12}>
      {children}
    </Tooltip>
  ) : (
    children
  );
}

function Body({ groups, docsUrl, ns, namespaces, onNs, collapsed, onToggle, onNavigate }: Omit<Props, "drawerOpen" | "onDrawerClose"> & { onNavigate?: () => void }) {
  const loc = useLocation();
  const names = namespaces.length ? namespaces : [ns];
  return (
    <>
      <div className="ab-side-head">
        <Brand size={28} hideName={collapsed} />
      </div>

      <div className="ab-side-ns">
        {collapsed ? (
          <Menu position="right-start" offset={12} width={200}>
            <Tooltip label={`Namespace: ${ns}`} position="right" offset={12}>
              <Menu.Target>
                <ActionIcon variant="default" size={40} radius="md" aria-label={`Namespace: ${ns}`}>
                  <IconFolder size={18} stroke={1.6} />
                </ActionIcon>
              </Menu.Target>
            </Tooltip>
            <Menu.Dropdown>
              <Menu.Label>Namespace</Menu.Label>
              {names.map((n) => (
                <Menu.Item key={n} onClick={() => onNs(n)} fw={n === ns ? 600 : 400}>
                  {n}
                </Menu.Item>
              ))}
            </Menu.Dropdown>
          </Menu>
        ) : (
          <Select label="Namespace" size="sm" allowDeselect={false} data={names} value={ns} onChange={(v) => v && onNs(v)} classNames={{ label: "ab-eyebrow" }} />
        )}
      </div>

      <nav className="ab-side-nav" aria-label="Main">
        {groups.map((g) => (
          <div key={g.title} className="ab-side-group">
            <div className="ab-eyebrow ab-side-title" aria-hidden={collapsed}>
              {collapsed ? <span className="ab-side-rule" /> : g.title}
            </div>
            {g.items.map((i) => {
              const active = loc.pathname.startsWith(i.to);
              return (
                <Tip key={i.to} on={collapsed} label={i.badge ? `${i.label} (${i.badge})` : i.label}>
                  <NavLink to={i.to} className="ab-link" data-active={active || undefined} aria-current={active ? "page" : undefined} aria-label={collapsed ? i.label : undefined} onClick={onNavigate}>
                    <i.icon size={19} stroke={1.6} className="ab-link-icon" />
                    <span className="ab-link-label">{i.label}</span>
                    {!!i.badge && (
                      <span className="ab-count" data-dot={collapsed || undefined}>
                        {collapsed ? <VisuallyHidden>{i.badge} pending</VisuallyHidden> : i.badge}
                      </span>
                    )}
                  </NavLink>
                </Tip>
              );
            })}
          </div>
        ))}
      </nav>

      <div className="ab-side-foot">
        <Tip on={collapsed} label="Documentation">
          <a className="ab-link" href={`${docsUrl}/docs/`} target="_blank" rel="noreferrer" aria-label={collapsed ? "Documentation" : undefined}>
            <IconBook size={19} stroke={1.6} className="ab-link-icon" />
            <span className="ab-link-label">Documentation</span>
            <IconExternalLink size={13} className="ab-link-ext" aria-hidden />
          </a>
        </Tip>
        <Tooltip label={collapsed ? "Expand sidebar" : "Collapse sidebar"} position="right" offset={12}>
          <button type="button" className="ab-link ab-collapse" onClick={onToggle} aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"} aria-expanded={!collapsed}>
            {collapsed ? <IconChevronsRight size={19} stroke={1.6} className="ab-link-icon" /> : <IconChevronsLeft size={19} stroke={1.6} className="ab-link-icon" />}
            <span className="ab-link-label">Collapse</span>
          </button>
        </Tooltip>
      </div>
    </>
  );
}

/** Desktop: animated, collapsible rail. Mobile (<sm): the same content in a drawer. */
export function Sidebar(props: Props) {
  const { drawerOpen, onDrawerClose, ...body } = props;
  return (
    <>
      <aside className="ab-sidebar" data-collapsed={props.collapsed || undefined}>
        <Body {...body} />
      </aside>
      <Drawer opened={drawerOpen} onClose={onDrawerClose} size={288} padding={0} withCloseButton={false} classNames={{ content: "ab-drawer", body: "ab-drawer-body" }} aria-label="Navigation">
        <div className="ab-sidebar ab-sidebar-mobile">
          <Body {...body} collapsed={false} onNavigate={onDrawerClose} />
        </div>
      </Drawer>
    </>
  );
}
