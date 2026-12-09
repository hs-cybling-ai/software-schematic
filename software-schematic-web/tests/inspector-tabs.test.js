// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { describe, it, expect } from 'vitest';
import { createInspectorTabs } from '../src/inspector-tabs.js';
describe('inspector tabs', () => {
  it('switches accessible panels without discarding metadata edits', () => {
    document.body.innerHTML = readFileSync('index.html', 'utf8');
    const root = document.querySelector('.inspector'); const tabs = createInspectorTabs(root);
    root.querySelector('#element-label').value = 'Unsaved label';
    root.querySelector('#build-tab').click();
    expect(root.querySelector('#metadata-view').hidden).toBe(true);
    expect(root.querySelector('#build-view').hidden).toBe(false);
    expect(root.querySelector('#build-tab').getAttribute('aria-selected')).toBe('true');
    root.querySelector('#build-tab').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    expect(document.activeElement.id).toBe('metadata-tab');
    expect(root.querySelector('#metadata-view').hidden).toBe(false);
    expect(root.querySelector('#element-label').value).toBe('Unsaved label');
    tabs.select('build-tab');
    expect(root.querySelector('#build-plan-panel').closest('[role="tabpanel"]').hidden).toBe(false);
  });
});
