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

interface ToolkitState {
  status: string;
  variant: 'neutral' | 'success' | 'warning';
  count: string | null;
  enabled: boolean;
  disabled: boolean;
  label: string;
}

interface WorkspaceActions {
  toggleToolkit: () => Promise<void>;
  addProject: () => void;
  settings: () => void;
  select: (path: string) => void;
  options: (project: Project, x: number, y: number) => void;
  subtitle: (project: Project) => string;
  sync: () => Promise<void>;
  addCompetitor: () => void;
  importApk: () => void;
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
  let renderToolkit: (state: ToolkitState) => void;

  function ToolkitControls() {
    const [toolkit, setToolkit] = useState<ToolkitState>({
      status: 'Checking…', variant: 'neutral', count: null, enabled: false, disabled: true, label: 'Apply all',
    });
    useLayoutEffect(() => { renderToolkit = setToolkit; }, []);
    return <>
      {createPortal(<>
        <Badge label={toolkit.status} variant={toolkit.variant} />
        {toolkit.count && <Badge label={toolkit.count} />}
      </>, document.getElementById('toolkit-status')!)}
      {createPortal(
        <Switch id="btn-agent-toolkit-apply-all" label={toolkit.label} value={toolkit.enabled}
          isDisabled={toolkit.disabled} size="sm" labelPosition="start"
          labelTooltip={toolkit.enabled ? 'Remove active workspace toolkit components'
            : 'Apply all core toolkit components. Optional MCPs stay off.'}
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
          {count > 0 && add}
        </>, document.getElementById('competitors-header')!)}
        {active && !count && createPortal(
          <EmptyState title="No competitors yet" description="Add a competitor app by link or import an APK."
            icon={<Smartphone size={40} strokeWidth={1.5} />}
            actions={<>
              {add}
              <Button id="dash-btn-empty-import-apk" label="Import APK" icon={<PackageOpen size={16} />}
                onClick={actions.importApk} />
            </>} />, document.getElementById('competitors-empty')!)}
      </Theme>
    ));
  }

  render([], null);
  return { render, showToast, renderToolkit };
}
