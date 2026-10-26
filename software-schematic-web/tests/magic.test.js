import { JSDOM } from 'jsdom';
import { describe, expect, it, vi } from 'vitest';
import { ASSISTANT_SCHEMA_VERSION } from '../src/assistant.js';
import { MagicClient, magicScope, magicNotes, prepareMagicProposal, magicDependencyGroups, applyMagicGroups, ownedBpmnGraph } from '../src/magic.js';

const snapshot = { version: ASSISTANT_SCHEMA_VERSION, requestId: 'request-1', sourceRevision: 'v1', scope: 'diagram', diagramKind: 'bpmn', diagramPath: 'sales/Order/main.bpmn', graph: { nodes: [], flows: [] } };
const node = (id, type = 'bpmn:Task') => ({ type: 'add_flow_node', diagramPath: snapshot.diagramPath, nodeId: id, bpmnType: type, label: id, name: null, x: 200, y: 200 });
const doc = id => ({ type: 'replace_node_markdown', diagramPath: snapshot.diagramPath, nodeId: id, markdown: `# ${id}\nSaved details` });
const flow = (id, sourceId, targetId) => ({ type: 'connect_sequence_flow', diagramPath: snapshot.diagramPath, flowId: id, sourceId, targetId });
const plan = operations => ({ version: ASSISTANT_SCHEMA_VERSION, requestId: snapshot.requestId, sourceRevision: snapshot.sourceRevision, summary: 'Draw', assumptions: [], warnings: [], operations });

describe('magic drawing recovery', () => {
  it('isolates exact node and diagram sessions', () => {
    expect(magicScope({ ...snapshot, scope: 'node', primaryNodeId: 'A' })).toEqual({ diagramPath: snapshot.diagramPath, kind: 'node', objectId: 'A' });
    expect(magicScope({ ...snapshot, scope: 'node', primaryNodeId: 'A' })).not.toEqual(magicScope({ ...snapshot, scope: 'node', primaryNodeId: 'B' }));
    expect(magicScope(snapshot).objectId).toBeNull();
  });
  it('retains unsaved input and uses the same id when an uncertain checkpoint is retried', async () => {
    const api = vi.fn().mockRejectedValueOnce(new Error('Disk unavailable')).mockResolvedValueOnce({ id: 'saved', checkpoint: 1, turns: [{ role: 'user', text: 'Draw checkout' }] });
    const client = new MagicClient(api); client.session = { id: 'saved', checkpoint: 0 };
    await expect(client.answer('Draw checkout')).rejects.toThrow('Disk unavailable');
    expect(client.pending).toBe('Draw checkout');
    expect(magicNotes(client.session, client.pending)).toContain('Draw checkout');
    await client.answer('Draw checkout');
    const requests = api.mock.calls.map(([, options]) => JSON.parse(options.body));
    expect(requests[0].requestId).toBe(requests[1].requestId); expect(client.pending).toBe('');
  });
  it('keeps valid components while omitting invalid siblings and dangling flows', () => {
    const result = prepareMagicProposal(plan([node('Good'), doc('Good'), node('Bad', 'bpmn:BadTask'), doc('Bad'), flow('Dangling', 'Good', 'Bad')]), snapshot);
    expect(result.proposal.operations.map(op => op.nodeId)).toEqual(['Good', 'Good']); expect(result.skipped).toHaveLength(2);
  });
  it('never salvages a stale or unsafe envelope', () => {
    expect(() => prepareMagicProposal({ ...plan([node('Good'), doc('Good')]), sourceRevision: 'old' }, snapshot)).toThrow('revision');
    expect(() => prepareMagicProposal(plan([node('Good'), doc('Good'), { ...node('Bad'), rawXml: '<xml/>' }]), snapshot)).toThrow('Unsafe');
  });
  it('orders hosts and connected objects before dependent groups and keeps docs with their owner', () => {
    const groups = magicDependencyGroups(plan([flow('Flow', 'A', 'B'), doc('A'), node('A'), node('B'), doc('B')]), snapshot.diagramPath);
    expect(groups.at(-1).operations[0].flowId).toBe('Flow');
    expect(groups.find(group => group.createdIds.has('A')).operations).toHaveLength(2);
  });
  it('continues drawing valid groups after an apply failure and skips its dependent flow', async () => {
    const applied = [], saved = [];
    const outcomes = await applyMagicGroups(plan([node('A'), doc('A'), node('B'), doc('B'), node('C'), doc('C'), flow('Flow', 'A', 'B')]), snapshot.diagramPath,
      async group => { if (group.operations[0].nodeId === 'B') throw new Error('Modeler failed and rolled back B'); applied.push(group.operations[0].nodeId); },
      async value => saved.push(structuredClone(value)));
    expect(applied).toEqual(['A', 'C']); expect(outcomes.map(o => o.status)).toEqual(['applied', 'failed', 'applied', 'skipped']); expect(saved.at(-1)).toEqual(outcomes);
  });
  it('stops further mutations when checkpointing or rollback fails', async () => {
    const apply = vi.fn().mockResolvedValue(undefined);
    await expect(applyMagicGroups(plan([node('A'), doc('A'), node('B'), doc('B')]), snapshot.diagramPath, apply, async () => { throw new Error('Disk full'); })).rejects.toThrow('Disk full');
    expect(apply).toHaveBeenCalledTimes(1);
    const error = Object.assign(new Error('Restore failed'), { rollbackFailed: true });
    const fail = vi.fn().mockRejectedValue(error);
    await expect(applyMagicGroups(plan([node('A'), doc('A'), node('B'), doc('B')]), snapshot.diagramPath, fail)).rejects.toThrow('Restore failed'); expect(fail).toHaveBeenCalledTimes(1);
  });
  it('exports skipped-object documentation and application results', () => {
    const notes = magicNotes({ scope: magicScope(snapshot), turns: [{ role: 'user', text: 'Checkout design' }], drafts: [doc('Bad')], applyOutcomes: [{ group: 'Bad', status: 'skipped' }] });
    expect(notes).toContain('Saved details'); expect(notes).toContain('skipped');
  });
});

describe('owned subprocess recovery', () => {
  it('isolates a bad child task while retaining the composition and its valid sibling', () => {
    const parentSnapshot = { ...snapshot, scope: 'node', primaryElementId: 'Parent', graph: { nodes: [{ id: 'Parent', type: 'bpmn:Task', status: 'open', name: null }], flows: [] } };
    const child = 'sales/Child/main.bpmn';
    const proposal = plan([
      { type: 'set_process_reference', diagramPath: snapshot.diagramPath, nodeId: 'Parent', qualifiedName: 'sales.Child' },
      { type: 'create_process', qualifiedName: 'sales.Child' },
      { ...node('Good'), diagramPath: child }, { ...doc('Good'), diagramPath: child },
      { ...node('Bad', 'bpmn:BadTask'), diagramPath: child }, { ...doc('Bad'), diagramPath: child },
    ]);
    const result = prepareMagicProposal(proposal, parentSnapshot);
    expect(result.proposal.operations).toHaveLength(4); expect(result.skipped).toHaveLength(1);
    const groups = magicDependencyGroups(result.proposal, parentSnapshot.diagramPath);
    expect(groups).toHaveLength(2); expect([...groups[1].dependencies]).toContain(groups[0].key);
  });
  it('supports a CMMN ProcessTask-owned BPMN composition without confusing diagram kinds', () => {
    const cmmn = { ...snapshot, diagramKind: 'cmmn', diagramPath: 'sales/main.cmmn', scope: 'node', primaryElementId: 'Parent', graph: { nodes: [{ id: 'Parent', type: 'cmmn:ProcessTask', status: 'open', name: 'sales.Child' }], flows: [] } };
    const proposal = plan([
      { type: 'open_process', qualifiedName: 'sales.Child' },
      { ...node('Receive', 'bpmn:ReceiveTask'), diagramPath: 'sales/Child/main.bpmn' },
      { ...doc('Receive'), diagramPath: 'sales/Child/main.bpmn' },
    ]);
    expect(prepareMagicProposal(proposal, cmmn).proposal.operations).toHaveLength(3);
  });
});

 it('reuses saved IDs from owned compositions after reload', () => {
  const parser = new (new JSDOM('').window.DOMParser)();
  const graph = ownedBpmnGraph('<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL"><process id="P"><startEvent id="Start"/><task id="Task" name="Saved task"/><sequenceFlow id="Flow" sourceRef="Start" targetRef="Task"/></process></definitions>', 'sales/Child/main.bpmn', parser);
  expect(graph.nodes.map(node => node.id)).toEqual(['Start', 'Task']);
  expect(graph.flows[0]).toMatchObject({ source: 'Start', target: 'Task' });
  expect(() => ownedBpmnGraph('<broken>', 'sales/Child/main.bpmn', parser)).toThrow('could not be read');
 });
