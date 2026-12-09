// @vitest-environment jsdom
import { it, expect } from 'vitest';
import { blockerImpact, questionOrder } from '../src/blocker-impact.js';

it('counts unique unfinished downstream tasks through diamonds and cycles', () => {
  const impact = blockerImpact([
    { id: 'a', dependsOn: ['d'] },
    { id: 'b', dependsOn: ['a'] },
    { id: 'c', dependsOn: ['a'] },
    { id: 'd', dependsOn: ['b', 'c'] },
    { id: 'done', state: 'complete', dependsOn: ['a'] },
    { id: 'retired', state: 'cancelled', dependsOn: ['a'] },
    { id: 'isolated' },
  ]);
  expect(impact('a')).toBe(3);
  expect(impact('isolated')).toBe(0);
});

it('defers reordering until focus leaves without replacing an answer field', async () => {
  const container = document.createElement('section'); document.body.append(container);
  const low = document.createElement('textarea'), high = document.createElement('textarea');
  container.append(low, high);
  const order = questionOrder(container);
  low.value = 'Keep this draft'; low.focus(); low.setSelectionRange(2, 5);
  order([high, low]);
  expect(container.firstChild).toBe(low);
  expect(document.activeElement).toBe(low);
  expect([low.selectionStart, low.selectionEnd]).toEqual([2, 5]);
  low.blur(); await Promise.resolve();
  expect(container.firstChild).toBe(high);
  expect(container.lastChild).toBe(low);
  expect(low.value).toBe('Keep this draft'); container.remove();
});
