function createModalPrimitives(dom, options: { onHide?: () => void } = {}) {
  let openRafId: number | null = null;

  function showModal() {
    if (dom.modalOverlay.style.display !== 'none' && dom.modalOverlay.classList.contains('is-open')) {
      return;
    }
    if (openRafId !== null) {
      cancelAnimationFrame(openRafId);
      openRafId = null;
    }
    dom.modalOverlay.classList.remove('is-open');
    dom.modalOverlay.style.display = '';
    void dom.modalOverlay.offsetWidth;
    openRafId = requestAnimationFrame(() => {
      openRafId = null;
      dom.modalOverlay.classList.add('is-open');
    });
  }

  function hideModal() {
    if (openRafId !== null) {
      cancelAnimationFrame(openRafId);
      openRafId = null;
    }
    dom.modalOverlay.classList.remove('is-open');
    dom.modalOverlay.style.display = 'none';
    if (dom.modal) {
      dom.modal.classList.remove('symlink-modal', 'competitor-modal', 'device-apk-modal', 'syncthing-modal', 'update-modal');
    }
    if (typeof options.onHide === 'function') {
      options.onHide();
    }
  }

  function initializeModalPrimitives() {
    dom.modalCloseBtn.addEventListener('click', hideModal);
    dom.modalOverlay.addEventListener('click', (e) => {
      if (e.target === dom.modalOverlay) hideModal();
    });
  }

  return {
    showModal,
    hideModal,
    initializeModalPrimitives,
  };
}

module.exports = {
  createModalPrimitives,
};
