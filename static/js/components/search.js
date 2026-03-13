/**
 * Global search component: nav bar icon → expand input → debounced search → dropdown
 */
const GlobalSearch = (() => {
  let debounceTimer = null;
  let isExpanded = false;

  function init() {
    const iconBtn = document.getElementById('search-icon-btn');
    const input = document.getElementById('global-search-input');
    const dropdown = document.getElementById('search-dropdown');

    iconBtn.addEventListener('click', () => {
      if (!isExpanded) {
        isExpanded = true;
        input.classList.add('expanded');
        input.focus();
      } else if (input.value.trim()) {
        // If already expanded and has text, navigate to full results
        navigateToSearch(input.value.trim());
      } else {
        collapse();
      }
    });

    input.addEventListener('input', () => {
      clearTimeout(debounceTimer);
      const q = input.value.trim();
      if (!q) {
        hideDropdown();
        return;
      }
      debounceTimer = setTimeout(() => doSearch(q), 300);
    });

    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        const q = input.value.trim();
        if (q) navigateToSearch(q);
      } else if (e.key === 'Escape') {
        collapse();
      }
    });

    // Close dropdown on outside click
    document.addEventListener('click', (e) => {
      if (
        !e.target.closest('#global-search-container')
      ) {
        collapse();
      }
    });
  }

  async function doSearch(q) {
    const dropdown = document.getElementById('search-dropdown');
    dropdown.innerHTML = '<div class="search-no-results">Searching...</div>';
    dropdown.classList.add('visible');

    try {
      const results = await API.search(q);
      renderDropdown(results, q);
    } catch (err) {
      dropdown.innerHTML = `<div class="search-no-results" style="color:var(--nerv-red)">${err.message}</div>`;
    }
  }

  function renderDropdown(results, q) {
    const dropdown = document.getElementById('search-dropdown');
    if (!results || results.length === 0) {
      dropdown.innerHTML = '<div class="search-no-results">No results</div>';
      return;
    }

    const html = results
      .slice(0, 10)
      .map((t) => {
        const statusClass = 'status-' + (t.status || 'open').toLowerCase().replace(/ /g, '_');
        return `
        <div class="search-result-item" data-id="${escapeHtml(t.id)}">
          <span class="task-id">${escapeHtml(t.id)}</span>
          <span class="task-title">${escapeHtml(t.title)}</span>
          <span class="status-pill ${statusClass}">${escapeHtml(t.status)}</span>
        </div>`;
      })
      .join('');

    dropdown.innerHTML = html;

    dropdown.querySelectorAll('.search-result-item').forEach((el) => {
      el.addEventListener('click', () => {
        const id = el.dataset.id;
        collapse();
        Router.navigate('/tasks/' + encodeURIComponent(id));
      });
    });
  }

  function hideDropdown() {
    const dropdown = document.getElementById('search-dropdown');
    dropdown.classList.remove('visible');
    dropdown.innerHTML = '';
  }

  function collapse() {
    isExpanded = false;
    const input = document.getElementById('global-search-input');
    input.classList.remove('expanded');
    input.value = '';
    hideDropdown();
  }

  function navigateToSearch(q) {
    collapse();
    Router.navigate('/tasks?q=' + encodeURIComponent(q));
  }

  function escapeHtml(str) {
    if (!str) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  return { init };
})();
