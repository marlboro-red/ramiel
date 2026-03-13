/**
 * Comments component — NGE NERV theme
 *
 * Usage:
 *   import { renderComments } from './comments.js';
 *   await renderComments(containerElement, 'task-id-123');
 */

const API_BASE = '/api';

// ── Helpers ──────────────────────────────────────────────────────────────────

function relativeTime(isoString) {
    if (!isoString) return '';
    const date = new Date(isoString);
    const now = new Date();
    const diffMs = now - date;
    const diffSec = Math.floor(diffMs / 1000);
    const diffMin = Math.floor(diffSec / 60);
    const diffHr = Math.floor(diffMin / 60);
    const diffDay = Math.floor(diffHr / 24);

    if (diffSec < 60) return 'just now';
    if (diffMin < 60) return `${diffMin}m ago`;
    if (diffHr < 24) return `${diffHr}h ago`;
    if (diffDay < 30) return `${diffDay}d ago`;

    return date.toLocaleDateString('en-US', {
        month: 'short',
        day: 'numeric',
        year: date.getFullYear() !== now.getFullYear() ? 'numeric' : undefined,
    });
}

function formatTimestamp(isoString) {
    if (!isoString) return '';
    const date = new Date(isoString);
    return date.toLocaleString('en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    });
}

function showToast(message, isError = false) {
    const existing = document.getElementById('comment-toast');
    if (existing) existing.remove();

    const toast = document.createElement('div');
    toast.id = 'comment-toast';
    toast.className = `comment-toast ${isError ? 'comment-toast--error' : ''}`;
    toast.textContent = message;
    document.body.appendChild(toast);

    setTimeout(() => toast.classList.add('comment-toast--visible'), 10);
    setTimeout(() => {
        toast.classList.remove('comment-toast--visible');
        setTimeout(() => toast.remove(), 300);
    }, 2500);
}

// ── API calls ────────────────────────────────────────────────────────────────

async function fetchComments(taskId) {
    const res = await fetch(`${API_BASE}/tasks/${taskId}/comments`);
    if (!res.ok) throw new Error(`Failed to fetch comments: ${res.status}`);
    return res.json(); // { comments: [...], count: N }
}

async function postComment(taskId, body) {
    const res = await fetch(`${API_BASE}/tasks/${taskId}/comments`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ body }),
    });
    if (!res.ok) {
        const err = await res.json().catch(() => ({ error: 'Unknown error' }));
        throw new Error(err.error || `HTTP ${res.status}`);
    }
    return res.json();
}

// ── Rendering ────────────────────────────────────────────────────────────────

function renderCommentCard(comment) {
    const card = document.createElement('div');
    card.className = 'comment-card';

    const header = document.createElement('div');
    header.className = 'comment-card__header';

    const author = document.createElement('span');
    author.className = 'comment-card__author';
    author.textContent = comment.author || 'unknown';

    const ts = document.createElement('span');
    ts.className = 'comment-card__timestamp';
    ts.textContent = relativeTime(comment.created_at);
    ts.title = formatTimestamp(comment.created_at);

    header.appendChild(author);
    header.appendChild(document.createTextNode(' · '));
    header.appendChild(ts);

    const body = document.createElement('div');
    body.className = 'comment-card__body';
    body.textContent = comment.body;

    card.appendChild(header);
    card.appendChild(body);
    return card;
}

function renderEmptyState(container) {
    const empty = document.createElement('div');
    empty.className = 'comment-empty';
    empty.textContent = 'No comments yet. Be the first to comment.';
    container.appendChild(empty);
}

function renderCommentForm(container, taskId, onSuccess) {
    const form = document.createElement('div');
    form.className = 'comment-form';

    const textarea = document.createElement('textarea');
    textarea.className = 'comment-form__textarea';
    textarea.placeholder = 'Write a comment...';
    textarea.rows = 3;

    // Auto-resize
    textarea.addEventListener('input', () => {
        textarea.style.height = 'auto';
        textarea.style.height = `${Math.max(textarea.scrollHeight, 72)}px`;
    });

    const footer = document.createElement('div');
    footer.className = 'comment-form__footer';

    const error = document.createElement('div');
    error.className = 'comment-form__error';
    error.hidden = true;

    const submitBtn = document.createElement('button');
    submitBtn.className = 'comment-form__submit';
    submitBtn.textContent = 'Submit ↵';
    submitBtn.type = 'button';

    async function submit() {
        const body = textarea.value.trim();
        if (!body) {
            error.textContent = 'Comment body cannot be empty';
            error.hidden = false;
            return;
        }
        error.hidden = true;
        submitBtn.disabled = true;
        submitBtn.textContent = 'Submitting…';

        try {
            await postComment(taskId, body);
            textarea.value = '';
            textarea.style.height = '';
            showToast('✓ Comment added');
            onSuccess();
        } catch (e) {
            error.textContent = e.message;
            error.hidden = false;
            showToast(e.message, true);
        } finally {
            submitBtn.disabled = false;
            submitBtn.textContent = 'Submit ↵';
        }
    }

    submitBtn.addEventListener('click', submit);

    // Ctrl+Enter submits
    textarea.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            submit();
        }
    });

    footer.appendChild(error);
    footer.appendChild(submitBtn);
    form.appendChild(textarea);
    form.appendChild(footer);
    container.appendChild(form);
}

// ── Public API ───────────────────────────────────────────────────────────────

/**
 * Render the full comment thread (list + add form) into `container`.
 * Clears and re-renders on each call (use after submit for refresh).
 */
export async function renderComments(container, taskId) {
    container.innerHTML = '';

    const section = document.createElement('section');
    section.className = 'comments-section';

    // Section header (count updated after fetch)
    const heading = document.createElement('div');
    heading.className = 'comments-section__heading';
    heading.textContent = 'COMMENTS';
    section.appendChild(heading);

    const thread = document.createElement('div');
    thread.className = 'comments-thread';
    section.appendChild(thread);

    container.appendChild(section);

    // Optimistic: show form immediately, load comments async
    let comments = [];
    try {
        const data = await fetchComments(taskId);
        comments = data.comments || [];
    } catch (e) {
        const errEl = document.createElement('div');
        errEl.className = 'comment-error';
        errEl.textContent = `Failed to load comments: ${e.message}`;
        thread.appendChild(errEl);
    }

    heading.textContent = `COMMENTS (${comments.length})`;

    if (comments.length === 0) {
        renderEmptyState(thread);
    } else {
        for (const c of comments) {
            thread.appendChild(renderCommentCard(c));
        }
    }

    // Add comment form — refresh on success
    renderCommentForm(section, taskId, () => renderComments(container, taskId));
}

/**
 * Post a comment and return the API response (for programmatic use).
 */
export async function submitComment(taskId, body) {
    return postComment(taskId, body);
}
