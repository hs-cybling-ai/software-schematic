import { describe, it, expect } from 'vitest';
import { executingNodeRefs, taskNodeRefs } from '../src/live-task-links.js';
import { refreshExecutingNodes, statusFor } from '../src/status-rendering.js';

describe('live goal task linkage', () => {
  const task = { nodeRef: null, systemRefs: ['pool'], state: 'running', attempt: { acknowledged: true, leaseUntil: 200 } };
  const state = (t = task) => ({ nodes: { pool: { input: { diagram: 'birth.bpmn', sourceId: 'Sponsor' } } }, sessions: { birth: { tasks: { t } } } });
  it('links goal work to its existing pool without guessing child nodes', () => {
    expect(taskNodeRefs(task)).toEqual(['pool']);
    expect([...executingNodeRefs(state(), 100)]).toEqual(['pool']);
    expect(taskNodeRefs({ nodeRef: 'pool', systemRefs: ['pool'] })).toEqual(['pool']);
  });
  it('excludes unacknowledged, expired, revoked, blocked and paused work', () => {
    for (const patch of [{ state: 'dispatched' }, { state: 'blocked' }, { attempt: { ...task.attempt, acknowledged: false } }, { attempt: { ...task.attempt, revoked: true } }, { attempt: { ...task.attempt, leaseUntil: 99 } }]) {
      expect(executingNodeRefs(state({ ...task, ...patch }), 100).size).toBe(0);
    }
    const paused = state(); paused.sessions.birth.paused = true;
    expect(executingNodeRefs(paused, 100).size).toBe(0);
  });
  it('restores saved status without changing the model or unrelated children', () => {
    const sponsor = { id: 'Sponsor' }, child = { id: 'Child' }, markers = new Map();
    const tab = { path: 'birth.bpmn', nodeStatuses: new Map(), adapter: { isStatusEligible: () => true, elementStatus: () => 'closed', elementLabel: e => e.id }, modeler: { get: service => service === 'canvas' ? { removeMarker() {}, addMarker(e, marker) { markers.set(e.id, marker); } } : { getAll: () => [sponsor, child], getGraphics: () => null } } };
    refreshExecutingNodes(tab, state(), 100);
    expect(statusFor(tab, sponsor)).toBe('in-progress');
    expect(statusFor(tab, child)).toBe('closed');
    expect(tab.nodeStatuses.size).toBe(0);
    refreshExecutingNodes(tab, state(), 201);
    expect(statusFor(tab, sponsor)).toBe('closed');
    expect(markers.get('Sponsor')).toBe('node-status-closed');
  });
  it('rolls descendant work up across diagrams and clears markers when work closes or disconnects', () => {
    const elements = [{ id: 'Root' }, { id: 'Other' }], markers = new Map();
    const tab = { path: 'main.cmmn', nodeStatuses: new Map(), adapter: { isStatusEligible: () => true, elementStatus: () => 'closed', elementLabel: e => e.id }, modeler: { get: service => service === 'canvas' ? { removeMarker() {}, addMarker(e, marker) { markers.set(e.id, marker); } } : { getAll: () => elements, getGraphics: () => null } } };
    const live = state();
    live.nodes.pool.status = 'open';
    live.nodes.root = { status: 'closed', input: { diagram: 'main.cmmn', sourceId: 'Root' } };
    live.nodes.other = { status: 'closed', input: { diagram: 'main.cmmn', sourceId: 'Other' } };
    live.scopeMembers = { root: ['root', 'middle', 'pool'], other: ['other'] };
    refreshExecutingNodes(tab, live, 100);
    expect(markers.get('Root')).toBe('node-status-in-progress');
    expect(markers.get('Other')).toBeUndefined();
    expect(statusFor(tab, elements[1])).toBe('closed');
    expect(live.nodes.root.status).toBe('closed');
    expect(tab.nodeStatuses.size).toBe(0);
    // An expired execution falls back to green while descendant work remains open.
    refreshExecutingNodes(tab, live, 201);
    expect(markers.get('Root')).toBe('node-status-open');
    live.nodes.pool.status = 'closed';
    refreshExecutingNodes(tab, live, 201);
    expect(markers.get('Root')).toBe('node-status-closed');
    refreshExecutingNodes(tab, live, 100);
    refreshExecutingNodes(tab, null, 100);
    expect(markers.get('Root')).toBe('node-status-closed');
  });

});
