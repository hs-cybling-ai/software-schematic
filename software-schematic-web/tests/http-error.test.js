import { describe, it, expect } from 'vitest';
import { httpError } from '../src/http-error.js';

describe('HTTP failure details', () => {
  it('preserves plain-text save validation errors', async () => {
    const error = await httpError(new Response('Failed to deserialize: missing field `expectedRevision`', { status: 422 }));
    expect(error.status).toBe(422);
    expect(error.message).toContain('missing field `expectedRevision`');
  });
  it('preserves revision conflict metadata for recovery', async () => {
    const error = await httpError(new Response(JSON.stringify({ error: 'Changed externally', code: 'revisionConflict', currentRevision: 'sha256:current' }), { status: 409 }));
    expect(error.message).toBe('Changed externally');
    expect(error.code).toBe('revisionConflict');
    expect(error.currentRevision).toBe('sha256:current');
  });
  it('falls back to the HTTP status for an empty body', async () => {
    expect((await httpError(new Response('', { status: 422, statusText: 'Unprocessable Entity' }))).message).toBe('422 Unprocessable Entity');
  });
});
