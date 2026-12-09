import { describe, it, expect, vi } from 'vitest';
import { conflictReapplyContent, RevisionQueue } from '../src/core.js';

describe('conflict reapply content', () => {
  it.each(['bpmn', 'cmmn'])('reapplies complete %s XML when the conflict has no merged value', async (extension) => {
    const xml = '<definitions id="local"/>';
    const conflict = { path: `main.${extension}`, currentRevision: 'sha256:external', localContent: xml };
    const writer = vi.fn().mockResolvedValue({ contentRevision: 'sha256:saved' });
    const queue = new RevisionQueue(writer);
    queue.setBaseRevision(conflict.path, conflict.currentRevision);
    await queue.enqueue(conflict.path, conflictReapplyContent(conflict));
    expect(writer).toHaveBeenCalledWith(conflict.path, xml, 1, 'sha256:external');
  });
  it('uses a string Markdown preview, including an empty document', () => {
    expect(conflictReapplyContent({ path: 'main.md', localContent: 'local', mergedContent: '' })).toBe('');
  });
  it('never uses a Markdown preview as diagram XML', () => {
    expect(conflictReapplyContent({ path: 'main.bpmn', localContent: '<xml/>', mergedContent: 'stale preview' })).toBe('<xml/>');
  });
  it('rejects missing content before issuing a save or changing revision state', async () => {
    const writer = vi.fn();
    const queue = new RevisionQueue(writer);
    await expect(queue.enqueue('main.bpmn', undefined)).rejects.toThrow('complete document content');
    expect(writer).not.toHaveBeenCalled();
    expect(queue.revisions.size).toBe(0);
    expect(() => conflictReapplyContent({ path: 'main.bpmn' })).toThrow('Local content is unavailable');
  });
});
