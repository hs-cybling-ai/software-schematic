// Reserve an identity before asynchronous UI work; event history is replayable.
export class ProposalReviews {
  constructor() { this.claimed = new Set(); }
  available(record) {
    return Boolean(record?.proposalId && record.state === 'awaitingReview' && !this.claimed.has(record.proposalId));
  }
  claim(record) {
    if (!this.available(record)) return false;
    this.claimed.add(record.proposalId);
    return true;
  }
  release(id) { this.claimed.delete(id); }
}
