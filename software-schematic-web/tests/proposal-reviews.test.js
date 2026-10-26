import { describe, expect, it } from 'vitest';
import { ProposalReviews } from '../src/proposal-reviews.js';

describe('runtime proposal review delivery', () => {
  const record = { proposalId: 'shared-diagram-change', state: 'awaitingReview' };
  it('claims before opening so replay and concurrent delivery cannot prompt twice', () => {
    const reviews = new ProposalReviews();
    expect(reviews.claim(record)).toBe(true);
    expect(reviews.claim({ ...record })).toBe(false);
    expect(reviews.available(record)).toBe(false);
  });
  it.each(['approved', 'applying', 'persisted', 'publishing', 'published', 'rejected', 'cancelled', 'conflicted', 'failed', 'rolledBack'])('does not reopen a %s proposal', state => {
    expect(new ProposalReviews().claim({ ...record, state })).toBe(false);
  });
  it('allows retry after opening fails', () => {
    const reviews = new ProposalReviews();
    reviews.claim(record);
    reviews.release(record.proposalId);
    expect(reviews.claim(record)).toBe(true);
  });
});
