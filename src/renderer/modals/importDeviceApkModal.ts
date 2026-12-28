const {
  extractPlayStorePackageName,
} = require('../../domain');

export type DevicePullApkResult = {
  success: boolean;
  apkPath?: string;
  apkName?: string;
  apkSize?: number;
  packageName?: string;
  appName?: string;
  serial?: string;
  splitCount?: number;
  isSplit?: boolean;
  error?: string;
};

type OpenImportDeviceApkModalOptions = {
  project: any;
  competitor?: {
    id: string;
    name: string;
    packageName?: string;
  } | null;
  initialPackageName?: string;
  dom: any;
  icons: Record<string, string>;
  configureModalFooter: (actions: Array<{ id: string; label: string; kind?: 'primary' | 'secondary'; danger?: boolean }>) => Record<string, HTMLElement>;
  showModal: () => void;
  hideModal: () => void;
  showToast: (message: string, type?: 'info' | 'success' | 'error') => void;
  focusModalInputLater: (el: HTMLElement) => void;
  bindModalEnterSubmit: (inputEl: HTMLElement, submitButton: HTMLElement) => void;
  withAsyncButtonState: (btn: HTMLElement, pending: string, action: () => Promise<any>, reset?: string) => Promise<any>;
  onSuccess: (result: DevicePullApkResult) => void;
};

const MAX_VISIBLE_PACKAGES = 120;

function escapeHtml(str: string): string {
  return String(str || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}

function normalizePackageInput(raw: string): string {
  let value = String(raw || '').trim();
  if (value.toLowerCase().startsWith('package:')) {
    value = value.slice('package:'.length).trim();
  }
  if (!value) return '';
  if (value.includes('://') || value.includes('?id=') || value.includes('&id=')) {
    return extractPlayStorePackageName(value) || value;
  }
  return value;
}

export function openImportDeviceApkModal({
  project,
  competitor = null,
  initialPackageName = '',
  dom,
  icons,
  configureModalFooter,
  showModal,
  hideModal,
  showToast,
  focusModalInputLater,
  bindModalEnterSubmit,
  withAsyncButtonState,
  onSuccess,
}: OpenImportDeviceApkModalOptions) {
  dom.modalTitle.textContent = competitor
    ? `Pull APK for ${competitor.name} (ADB)`
    : 'Import APK from Device (ADB)';
  dom.modal.classList.add('device-apk-modal');

  const defaultPkg = (competitor?.packageName || initialPackageName || '').trim();

  dom.modalBody.innerHTML = `
    <div class="form-group" style="margin-bottom: 14px;">
      <label class="form-label" style="display:flex; justify-content:space-between; align-items:center;">
        <span>Target Android Device (ADB)</span>
        <span id="adb-import-device-status" style="font-size: 11px; font-weight: normal; color: var(--text-muted);">Checking devices...</span>
      </label>
      <div class="adb-device-row">
        <select class="form-input" id="adb-import-device" style="flex: 1; height: 38px;">
          <option value="">Detecting Android devices...</option>
        </select>
        <button type="button" class="btn-secondary btn-small" id="adb-import-refresh-devices" title="Refresh connected ADB devices" style="white-space: nowrap; padding: 0 12px; height: 38px; display: inline-flex; align-items: center; gap: 6px;">
          ${icons.refresh || ''}
          <span>Refresh</span>
        </button>
      </div>
    </div>

    <div class="form-group" style="margin-bottom: 14px;">
      <label class="form-label">Package Name <strong style="color:var(--red);">*</strong></label>
      <input class="form-input" id="adb-import-pkg" placeholder="e.g. com.mservice.momotransfer or Play Store URL" value="${escapeHtml(defaultPkg)}" autocomplete="off" spellcheck="false" style="height: 38px; font-family: var(--font-mono); font-size: 12.5px;" />
      <span class="form-hint">Type an Android package name, paste a Play Store URL, or select an installed app below. Split APKs are bundled as <code>.apks</code> automatically.</span>
    </div>

    <div class="form-group" style="margin-bottom: 4px;">
      <div class="adb-pkg-panel">
        <div class="adb-pkg-panel-header">
          <div class="adb-pkg-panel-title-group">
            <span class="adb-pkg-panel-title">Installed Apps on Device</span>
            <span class="dash-count-badge" id="adb-import-pkg-count">0</span>
          </div>
          <label class="adb-pkg-system-toggle" title="Include system packages (pm list packages)">
            <input type="checkbox" id="adb-import-include-system" />
            <span>System apps</span>
          </label>
        </div>
        <div class="adb-pkg-list" id="adb-import-pkg-list">
          <div class="adb-pkg-empty">Connecting to Android device...</div>
        </div>
      </div>
    </div>
  `;

  const deviceSelect = dom.modalBody.querySelector('#adb-import-device') as HTMLSelectElement;
  const deviceStatus = dom.modalBody.querySelector('#adb-import-device-status') as HTMLElement;
  const refreshDevicesBtn = dom.modalBody.querySelector('#adb-import-refresh-devices') as HTMLButtonElement;
  const pkgInput = dom.modalBody.querySelector('#adb-import-pkg') as HTMLInputElement;
  const includeSystemCheckbox = dom.modalBody.querySelector('#adb-import-include-system') as HTMLInputElement;
  const pkgCountBadge = dom.modalBody.querySelector('#adb-import-pkg-count') as HTMLElement;
  const pkgListEl = dom.modalBody.querySelector('#adb-import-pkg-list') as HTMLElement;

  const { 'modal-cancel': cancelBtn, 'modal-confirm': confirmBtn } = configureModalFooter([
    { id: 'modal-cancel', label: 'Cancel' },
    { id: 'modal-confirm', label: `${icons.device || ''} Pull &amp; Import APK`, kind: 'primary' },
  ]);
  const defaultConfirmLabel = confirmBtn.innerHTML;

  let isClosed = false;
  let installedPackages: string[] = [];
  let pkgLoadState: 'idle' | 'loading' | 'ready' | 'error' = 'idle';
  let pkgLoadError = '';
  let pkgLoadToken = 0;

  function renderPackageList() {
    if (isClosed) return;
    if (pkgLoadState === 'loading') {
      pkgCountBadge.textContent = '…';
      pkgListEl.innerHTML = `<div class="adb-pkg-empty"><span class="spinner" style="width:12px; height:12px; border-width:2px;"></span><span>Loading installed packages...</span></div>`;
      return;
    }
    if (pkgLoadState === 'error') {
      pkgCountBadge.textContent = '0';
      pkgListEl.innerHTML = `<div class="adb-pkg-empty is-error">${escapeHtml(pkgLoadError || 'Could not load installed packages.')}</div>`;
      return;
    }
    if (pkgLoadState === 'idle') {
      pkgCountBadge.textContent = '0';
      pkgListEl.innerHTML = `<div class="adb-pkg-empty">Connect an authorized Android device to browse installed apps.</div>`;
      return;
    }

    const rawQuery = pkgInput.value.trim();
    const extracted = normalizePackageInput(rawQuery).toLowerCase();
    const query = extracted || rawQuery.toLowerCase();
    const matches = query
      ? installedPackages.filter((p) => p.toLowerCase().includes(query))
      : installedPackages;

    pkgCountBadge.textContent = query
      ? `${matches.length}/${installedPackages.length}`
      : String(installedPackages.length);

    if (!matches.length) {
      pkgListEl.innerHTML = `<div class="adb-pkg-empty">${query ? `No installed packages match "${escapeHtml(rawQuery)}".` : 'No installed packages found on this device.'}</div>`;
      return;
    }

    const visible = matches.slice(0, MAX_VISIBLE_PACKAGES);
    const remaining = matches.length - visible.length;
    const currentSelected = extracted;

    pkgListEl.innerHTML = visible
      .map((pkg) => {
        const selectedClass = pkg.toLowerCase() === currentSelected ? ' is-selected' : '';
        return `<button type="button" class="adb-pkg-item${selectedClass}" data-pkg="${escapeHtml(pkg)}" title="Click to select ${escapeHtml(pkg)} (double-click to pull)">${escapeHtml(pkg)}</button>`;
      })
      .join('') + (remaining > 0
      ? `<div class="adb-pkg-more">+${remaining} more — keep typing to filter</div>`
      : '');
  }

  async function loadPackagesForSelectedDevice() {
    const serial = deviceSelect.value.trim();
    if (!serial) {
      pkgLoadState = 'idle';
      installedPackages = [];
      pkgLoadError = '';
      renderPackageList();
      return;
    }

    const token = ++pkgLoadToken;
    pkgLoadState = 'loading';
    pkgLoadError = '';
    renderPackageList();

    try {
      const res = await window.api.deviceListPackages({
        serial,
        includeSystem: includeSystemCheckbox.checked,
      });
      if (isClosed || token !== pkgLoadToken) return;
      if (res?.success && Array.isArray(res.packages)) {
        installedPackages = res.packages;
        pkgLoadState = 'ready';
      } else {
        installedPackages = [];
        pkgLoadState = 'error';
        pkgLoadError = res?.error || 'Failed to read installed packages.';
      }
    } catch (err: any) {
      if (isClosed || token !== pkgLoadToken) return;
      installedPackages = [];
      pkgLoadState = 'error';
      pkgLoadError = err?.message || String(err);
    }
    renderPackageList();
  }

  async function loadDevices() {
    refreshDevicesBtn.disabled = true;
    deviceStatus.textContent = 'Checking devices...';
    deviceStatus.style.color = 'var(--text-muted)';

    try {
      const res = await window.api.deviceList();
      if (isClosed) return;
      const devices = Array.isArray(res?.devices) ? res.devices : [];
      const online = devices.filter((d: any) => d.state === 'device');

      if (!devices.length) {
        deviceSelect.innerHTML = `<option value="">No Android device detected</option>`;
        deviceSelect.disabled = true;
        deviceStatus.textContent = 'No device connected';
        deviceStatus.style.color = 'var(--text-muted)';
        pkgLoadState = 'idle';
        installedPackages = [];
        renderPackageList();
        return;
      }

      const prevSelected = deviceSelect.value;
      const preferredOnline =
        online.find((d: any) => d.serial === prevSelected) ||
        online.find((d: any) => d.isActive) ||
        online[0];

      deviceSelect.disabled = false;
      deviceSelect.innerHTML = devices
        .map((d: any) => {
          const isOnline = d.state === 'device';
          const labelBase = d.marketName || d.model || d.serial;
          const label = isOnline
            ? `${labelBase} (${d.serial})`
            : `${labelBase} (${d.serial}) — ${d.state}`;
          const selected = preferredOnline && d.serial === preferredOnline.serial ? ' selected' : '';
          const disabled = isOnline ? '' : ' disabled';
          return `<option value="${escapeHtml(isOnline ? d.serial : '')}"${selected}${disabled}>${escapeHtml(label)}</option>`;
        })
        .join('');

      if (preferredOnline) {
        deviceSelect.value = preferredOnline.serial;
        deviceStatus.textContent = `${online.length} online`;
        deviceStatus.style.color = 'var(--green)';
        await loadPackagesForSelectedDevice();
      } else {
        deviceSelect.value = '';
        deviceStatus.textContent = devices[0].state === 'unauthorized'
          ? 'Authorize USB debugging on device'
          : `Device ${devices[0].state}`;
        deviceStatus.style.color = '#fbbf24';
        pkgLoadState = 'error';
        pkgLoadError = devices[0].state === 'unauthorized'
          ? 'Accept the "Allow USB debugging?" prompt on your Android device, then click Refresh.'
          : `Device is currently ${devices[0].state}.`;
        installedPackages = [];
        renderPackageList();
      }
    } catch (err: any) {
      if (isClosed) return;
      deviceSelect.innerHTML = `<option value="">ADB unavailable</option>`;
      deviceSelect.disabled = true;
      deviceStatus.textContent = 'ADB error';
      deviceStatus.style.color = 'var(--red)';
      pkgLoadState = 'error';
      pkgLoadError = err?.message || String(err);
      installedPackages = [];
      renderPackageList();
    } finally {
      if (!isClosed) {
        refreshDevicesBtn.disabled = false;
      }
    }
  }

  pkgListEl.addEventListener('click', (e: MouseEvent) => {
    const item = (e.target as HTMLElement | null)?.closest('.adb-pkg-item') as HTMLElement | null;
    if (!item) return;
    const pkg = item.dataset.pkg || '';
    if (!pkg) return;
    pkgInput.value = pkg;
    renderPackageList();
    pkgInput.focus();
  });

  pkgListEl.addEventListener('dblclick', (e: MouseEvent) => {
    const item = (e.target as HTMLElement | null)?.closest('.adb-pkg-item') as HTMLElement | null;
    if (!item) return;
    const pkg = item.dataset.pkg || '';
    if (!pkg) return;
    pkgInput.value = pkg;
    confirmBtn.click();
  });

  pkgInput.addEventListener('input', () => {
    renderPackageList();
  });

  deviceSelect.addEventListener('change', () => {
    void loadPackagesForSelectedDevice();
  });

  includeSystemCheckbox.addEventListener('change', () => {
    void loadPackagesForSelectedDevice();
  });

  refreshDevicesBtn.addEventListener('click', (e: Event) => {
    e.preventDefault();
    void loadDevices();
  });

  const closeModal = () => {
    isClosed = true;
    hideModal();
  };

  cancelBtn.addEventListener('click', closeModal);

  confirmBtn.addEventListener('click', async () => {
    const pkg = normalizePackageInput(pkgInput.value);
    if (!pkg) {
      showToast('Please enter a valid Android package name', 'error');
      pkgInput.focus();
      return;
    }
    if (!project?.path) {
      showToast('Please select a project first', 'error');
      return;
    }

    pkgInput.value = pkg;
    const selectedSerial = deviceSelect.disabled ? '' : deviceSelect.value.trim();
    showToast(`Pulling ${pkg} from device via ADB...`, 'info');

    const res: DevicePullApkResult = await withAsyncButtonState(
      confirmBtn,
      'Pulling APK...',
      async () => {
        try {
          return await window.api.devicePullApk({
            projectPath: project.path,
            packageName: pkg,
            serial: selectedSerial || undefined,
            competitorId: competitor?.id || undefined,
          });
        } catch (err: any) {
          return { success: false, error: err?.message || String(err) };
        }
      },
      defaultConfirmLabel
    );

    if (res?.success && res.apkPath) {
      const splitNote = res.isSplit && res.splitCount
        ? ` (${res.splitCount} split APKs)`
        : '';
      showToast(`Pulled ${res.packageName || pkg}${splitNote}`, 'success');
      // Hide this modal BEFORE invoking onSuccess so callers that open another modal stay open.
      closeModal();
      onSuccess(res);
    } else {
      showToast(`Pull failed: ${res?.error || 'Unknown error'}`, 'error');
    }
  });

  bindModalEnterSubmit(pkgInput, confirmBtn);

  showModal();
  focusModalInputLater(pkgInput);
  void loadDevices();
}
