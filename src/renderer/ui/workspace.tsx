import { useLayoutEffect, useState } from 'react';
import { createPortal, flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { Theme } from '@astryxdesign/core/theme';
import { neutralTheme } from '@astryxdesign/theme-neutral/built';
import { Button } from '@astryxdesign/core/Button';
import { Heading } from '@astryxdesign/core/Heading';
import { List, ListItem } from '@astryxdesign/core/List';
import { Avatar } from '@astryxdesign/core/Avatar';
import { Switch } from '@astryxdesign/core/Switch';
import { Badge } from '@astryxdesign/core/Badge';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { ToastViewport, useToast, type ShowToastFn } from '@astryxdesign/core/Toast';
import {
  ChevronRight, CircleCheck, Copy, Ellipsis, FolderOpen, FolderPlus,
  FolderSymlink, Layers, MonitorSmartphone, PackageOpen, PanelRight, Plus, RefreshCw, RotateCcw,
  Settings, Smartphone, Toolbox, TriangleAlert,
} from 'lucide-react';

// Static shell icons share the dashboard's Lucide set. Keep the existing
// button elements so their native listeners, state indicators and labels survive.
const shellIcons = {
  ChevronRight, FolderOpen, FolderSymlink, Layers, MonitorSmartphone,
  PanelRight, RefreshCw, RotateCcw, Toolbox,
};

function mountShellIcons() {
  return Array.from(document.querySelectorAll<HTMLElement>('[data-icon]'), (host, index) => {
    const name = host.dataset.icon!;
    if (!Object.hasOwn(shellIcons, name)) return null;
    const Icon = shellIcons[name as keyof typeof shellIcons];
    return createPortal(<Icon size="1em" strokeWidth={1.8} aria-hidden="true" />, host, index);
  });
}

interface Project {
  name: string;
  path: string;
  competitors?: unknown[];
}

export type ToolkitTarget = 'antigravity' | 'claude' | 'codex';

const ANTIGRAVITY_TARGET_ICON = (
  <img src="icons/antigravity.svg" width={14} height={14} alt="" aria-hidden="true" className="toolkit-target-icon" />
);

const CLAUDE_TARGET_ICON = (
  <svg width={14} height={14} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className="toolkit-target-icon">
    <path d="m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z" />
  </svg>
);

const CODEX_TARGET_ICON = (
  <svg width={14} height={14} viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd" aria-hidden="true" className="toolkit-target-icon">
    <path clipRule="evenodd" d="M8.086.457a6.105 6.105 0 013.046-.415c1.333.153 2.521.72 3.564 1.7a.117.117 0 00.107.029c1.408-.346 2.762-.224 4.061.366l.063.03.154.076c1.357.703 2.33 1.77 2.918 3.198.278.679.418 1.388.421 2.126a5.655 5.655 0 01-.18 1.631.167.167 0 00.04.155 5.982 5.982 0 011.578 2.891c.385 1.901-.01 3.615-1.183 5.14l-.182.22a6.063 6.063 0 01-2.934 1.851.162.162 0 00-.108.102c-.255.736-.511 1.364-.987 1.992-1.199 1.582-2.962 2.462-4.948 2.451-1.583-.008-2.986-.587-4.21-1.736a.145.145 0 00-.14-.032c-.518.167-1.04.191-1.604.185a5.924 5.924 0 01-2.595-.622 6.058 6.058 0 01-2.146-1.781c-.203-.269-.404-.522-.551-.821a7.74 7.74 0 01-.495-1.283 6.11 6.11 0 01-.017-3.064.166.166 0 00.008-.074.115.115 0 00-.037-.064 5.958 5.958 0 01-1.38-2.202 5.196 5.196 0 01-.333-1.589 6.915 6.915 0 01.188-2.132c.45-1.484 1.309-2.648 2.577-3.493.282-.188.55-.334.802-.438.286-.12.573-.22.861-.304a.129.129 0 00.087-.087A6.016 6.016 0 015.635 2.31C6.315 1.464 7.132.846 8.086.457zm-.804 7.85a.848.848 0 00-1.473.842l1.694 2.965-1.688 2.848a.849.849 0 001.46.864l1.94-3.272a.849.849 0 00.007-.854l-1.94-3.393zm5.446 6.24a.849.849 0 000 1.695h4.848a.849.849 0 000-1.696h-4.848z" />
  </svg>
);

interface ToolkitState {
  target: ToolkitTarget;
  targetLabel: string;
  targetDisabled?: boolean;
  status: string;
  variant: 'neutral' | 'success' | 'warning';
  count: string | null;
  enabled: boolean;
  disabled: boolean;
  label: string;
}

interface WorkspaceActions {
  toggleToolkit: () => Promise<void>;
  selectToolkitTarget: (target: ToolkitTarget) => void;
  addProject: () => void;
  settings: () => void;
  select: (path: string) => void;
  options: (project: Project, x: number, y: number) => void;
  subtitle: (project: Project) => string;
  sync: () => Promise<void>;
  addCompetitor: () => void;
  importApk: () => void;
  importApkFromDevice: () => void;
}

function ProjectList({ projects, active, actions }: {
  projects: Project[];
  active: Project | null;
  actions: WorkspaceActions;
}) {
  return (
    <List aria-label="Projects" density="compact" hasDividers={false}>
      {projects.map(project => (
        <ListItem key={project.path} className="sidebar-project-item" data-project-path={project.path}
          isSelected={project.path === active?.path}
          startContent={<Avatar name={project.name} size={32} shape="rounded" tooltip={false} />}
          label={<span className="project-label" title={project.path}>{project.name}</span>}
          description={<span className="project-label">{actions.subtitle(project)}</span>}
          onClick={() => actions.select(project.path)}
          onContextMenu={event => {
            event.preventDefault();
            event.stopPropagation();
            actions.options(project, event.clientX, event.clientY);
          }}
          endContent={
            <Button label={`Options for ${project.name}`} isIconOnly icon={<Ellipsis size={16} />}
              variant="ghost" size="sm" data-action="project-options"
              onClick={event => {
                event.stopPropagation();
                const rect = event.currentTarget.getBoundingClientRect();
                actions.options(project, rect.left, rect.bottom);
              }} />
          }
        />
      ))}
    </List>
  );
}

// All portals share one theme and notification viewport. The host elements
// stay in the desktop shell so its resize and screen visibility logic still applies.
export function mountWorkspace(actions: WorkspaceActions) {
  const root = createRoot(document.getElementById('astryx-root')!);
  const icons = mountShellIcons();
  let notify: ShowToastFn;
  let renderToolkit: (next: ToolkitState | ((prev: ToolkitState) => ToolkitState)) => void;

  function ToolkitControls() {
    const [toolkit, setToolkit] = useState<ToolkitState>({
      target: 'antigravity',
      targetLabel: 'Antigravity',
      targetDisabled: false,
      status: 'Checking…',
      variant: 'neutral',
      count: null,
      enabled: false,
      disabled: true,
      label: 'Apply all',
    });
    useLayoutEffect(() => { renderToolkit = setToolkit; }, []);
    return <>
      {createPortal(<>
        <Badge label={toolkit.status} variant={toolkit.variant} />
        {toolkit.count && <Badge label={toolkit.count} />}
      </>, document.getElementById('toolkit-status')!)}
      {createPortal(
        <SegmentedControl
          value={toolkit.target}
          onChange={value => actions.selectToolkitTarget(value as ToolkitTarget)}
          label="Toolkit deployment target"
          size="sm"
          isDisabled={Boolean(toolkit.targetDisabled)}
        >
          <SegmentedControlItem value="antigravity" label="Antigravity" icon={ANTIGRAVITY_TARGET_ICON} />
          <SegmentedControlItem value="claude" label="Claude Code" icon={CLAUDE_TARGET_ICON} />
          <SegmentedControlItem value="codex" label="Codex" icon={CODEX_TARGET_ICON} />
        </SegmentedControl>,
        document.getElementById('toolkit-target-selector')!,
      )}
      {createPortal(
        <Switch id="btn-agent-toolkit-apply-all" label={toolkit.label} value={toolkit.enabled}
          isDisabled={toolkit.disabled} size="sm" labelPosition="start"
          labelTooltip={toolkit.enabled
            ? `Remove active ${toolkit.targetLabel} toolkit components`
            : `Apply all core ${toolkit.targetLabel} toolkit components. Optional MCPs stay off.`}
          onChange={actions.toggleToolkit} />, document.getElementById('toolkit-switch')!)}
    </>;
  }

  function Notifications() {
    const toast = useToast();
    useLayoutEffect(() => { notify = toast; }, [toast]);
    return <ToastViewport position="bottomEnd" />;
  }

  function showToast(message: string, type = 'info') {
    const icon = type === 'success' ? <CircleCheck size={16} />
      : type === 'warning' ? <TriangleAlert size={16} /> : null;
    notify({
      type: type === 'error' ? 'error' : 'info',
      body: <span className="notification-body">{icon}{message}</span>,
      isAutoHide: true,
      autoHideDuration: 3500,
    });
  }

  function render(projects: Project[], active: Project | null) {
    const count = active?.competitors?.length ?? 0;
    const revealLabel = window.api.platform === 'darwin' ? 'Reveal in Finder' : 'Reveal in Explorer';
    const add = <Button id="dash-btn-add-competitor" label="Add competitor" variant="primary"
      icon={<Plus size={16} />} onClick={actions.addCompetitor} />;
    const importFromDevice = <Button id="dash-btn-import-device-apk" label="Import from device"
      variant="secondary" icon={<Smartphone size={16} />}
      tooltip="Pull an APK from a connected Android device by package name via ADB"
      onClick={actions.importApkFromDevice} />;

    // The existing renderer focuses and scrolls to these controls immediately.
    flushSync(() => root.render(
      <Theme theme={neutralTheme} mode="dark">
        {icons}
        <Notifications />
        <ToolkitControls />
        {createPortal(<>
          <Heading level={4} accessibilityLevel={2}>Projects</Heading>
          <div className="sidebar-actions">
            <Button id="btn-settings" label="Settings" isIconOnly variant="ghost"
              icon={<Settings size={18} />} onClick={actions.settings} />
            <Button id="btn-add-project" label="Add project" isIconOnly variant="secondary"
              icon={<Plus size={18} />} onClick={actions.addProject} />
          </div>
        </>, document.getElementById('project-navigation')!)}
        {createPortal(<ProjectList projects={projects} active={active} actions={actions} />,
          document.getElementById('projects-container')!)}
        {!active && createPortal(
          <EmptyState headingLevel={1} title="Add your first project"
            description="Choose a local project folder to set up your business analysis workspace."
            icon={<FolderPlus size={40} strokeWidth={1.5} />}
            actions={<>
              <Button id="btn-dashboard-add-first" label="Add project" variant="primary" size="lg"
                icon={<Plus size={16} />} onClick={actions.addProject} />
              <Button id="btn-dashboard-empty-settings" label="Settings" size="lg"
                icon={<Settings size={16} />} onClick={actions.settings} />
            </>} />, document.getElementById('dashboard-empty-state')!)}
        {active && createPortal(<>
          <div className="dash-project-info">
            <Heading level={1} maxLines={1} id="dash-project-name">{active.name}</Heading>
            <div className="dash-path-row">
              <span className="dash-path-text" title={active.path}>{active.path}</span>
              <Button id="dash-btn-copy-path" label="Copy project path" isIconOnly size="sm" variant="ghost"
                icon={<Copy size={16} />} onClick={async () => {
                  try {
                    await navigator.clipboard.writeText(active.path);
                    showToast('Project path copied to clipboard', 'success');
                  } catch {
                    showToast('Could not copy the project path', 'error');
                  }
                }} />
              <Button id="dash-btn-reveal-path" label={revealLabel} isIconOnly size="sm" variant="ghost"
                icon={<FolderOpen size={16} />} onClick={() => window.api.openInExplorer(active.path)} />
            </div>
          </div>
          <Button id="dash-btn-sync-config" label="Sync to config" icon={<RefreshCw size={16} />}
            tooltip="Sync project links and competitors to ba-project-config.md" clickAction={actions.sync} />
        </>, document.getElementById('project-header')!)}
        {active && createPortal(<>
          <div className="dash-section-title-group">
            <Heading level={3} accessibilityLevel={2}>Competitors</Heading>
            <Badge label={String(count)} />
          </div>
          {count > 0 && <div className="dash-section-actions">{importFromDevice}{add}</div>}
        </>, document.getElementById('competitors-header')!)}
        {active && !count && createPortal(
          <EmptyState title="No competitors yet" description="Add a competitor app by link, local APK, or pull from a connected Android device via ADB."
            icon={<Smartphone size={40} strokeWidth={1.5} />}
            actions={<>
              {add}
              <Button id="dash-btn-empty-import-apk" label="Import APK" icon={<PackageOpen size={16} />}
                onClick={actions.importApk} />
              <Button id="dash-btn-empty-import-device-apk" label="Import from device" icon={<Smartphone size={16} />}
                tooltip="Pull an APK from a connected Android device by package name via ADB"
                onClick={actions.importApkFromDevice} />
            </>} />, document.getElementById('competitors-empty')!)}
      </Theme>
    ));
  }

  render([], null);
  return { render, showToast, renderToolkit };
}
