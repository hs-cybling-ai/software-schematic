import { compositionFolderForQualifiedName } from './core.js';
import { ASSISTANT_SCHEMA_VERSION, DIAGRAM_OPERATION_REGISTRY, MAX_OPERATIONS, validateProposal } from './assistant.js';

export const MAGIC_QUESTION_LIMIT = 4;
export function magicScope(snapshot) {
  return { diagramPath: snapshot.diagramPath, kind: snapshot.scope, objectId: snapshot.primaryElementId || snapshot.primaryNodeId || snapshot.primaryEdgeId || null };
}
export function magicNotes(session, pending = '') {
  const lines = ['# Saved diagram design', '', `Diagram: ${session?.scope?.diagramPath || ''}`, `Object: ${session?.scope?.objectId || 'Complete diagram'}`, '', ...((session?.turns || []).flatMap(turn => [`## ${turn.role}`, '', turn.text, '']))];
  for (const draft of session?.drafts || []) lines.push(`## Draft: ${draft.nodeId || draft.edgeId || 'diagram'}`, '', draft.markdown || '', '');
  for (const outcome of session?.applyOutcomes || []) lines.push(`Application: ${JSON.stringify(outcome)}`, '');
  for (const diagnostic of session?.diagnostics || []) lines.push(`- ${diagnostic.message}`);
  if (pending) lines.push('', '## Pending unsaved input', '', pending);
  return lines.join('\n');
}
export class MagicClient {
  constructor(api, path = value => value) { this.api = api; this.path = path; this.session = null; this.pending = ''; this.pendingRequest = null; this.scope = null; }
  async open(snapshot) { this.scope = magicScope(snapshot); this.session = await this.api(this.path('/api/assistant/magic'), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(magicScope(snapshot)) }); return this.session; }
  async update(action, extra = {}, requestId = globalThis.crypto.randomUUID()) {
    if (!this.session) throw new Error('Open this object’s saved design first');
    this.session = await this.api(this.path(`/api/assistant/magic/${this.session.id}`), { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ checkpoint: this.session.checkpoint, requestId, action, ...extra }) }); return this.session;
  }
  async answer(text) {
    // Retry an uncertain write with the same ID; never silently duplicate an accepted answer.
    if (this.pending !== text || !this.pendingRequest) this.pendingRequest = globalThis.crypto.randomUUID();
    this.pending = text;
    const session = await this.update('answer', { text }, this.pendingRequest);
    this.pending = ''; this.pendingRequest = null; return session;
  }
  async generate(snapshot, { draw = false, signal } = {}) {
    const requestId = globalThis.crypto.randomUUID();
    this.session = await this.api(this.path(`/api/assistant/magic/${this.session.id}/generate`), { method: 'POST', headers: { 'content-type': 'application/json' }, signal, body: JSON.stringify({ checkpoint: this.session.checkpoint, requestId, snapshot, draw }) }); return this.session;
  }
  async refresh() { this.session = await this.api(this.path(`/api/assistant/magic/${this.session.id}`)); return this.session; }
  async exportNotes() { return this.api(this.path('/api/assistant/magic/notes'), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(this.scope) }); }
  async fresh(snapshot) { if (!this.session) { this.session = await this.api(this.path('/api/assistant/magic/reset'), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(magicScope(snapshot)) }); return this.session; } await this.api(this.path(`/api/assistant/magic/${this.session.id}`), { method: 'DELETE' }); this.pending = ''; this.pendingRequest = null; return this.open(snapshot); }
}
const objectId = op => op.nodeId || op.elementId || op.edgeId || op.participantId || op.flowId || op.connectionId;
const creates = op => ['add_flow_node', 'add_plan_item', 'add_participant', 'add_bpmn_element', 'connect_sequence_flow', 'connect_message_flow', 'connect_bpmn', 'connect_cmmn'].includes(op.type);
const childPath = name => `${compositionFolderForQualifiedName(name)}/main.bpmn`;
export function magicDependencyGroups(proposal, activePath) {
  const links = new Map(proposal.operations.filter(op => op.type === 'set_process_reference').map(op => [op.nodeId, childPath(op.qualifiedName)]));
  const groups = new Map();
  proposal.operations.forEach((op, index) => {
    const path = op.diagramPath || activePath;
    const key = ['create_process', 'open_process'].includes(op.type) ? `process:${childPath(op.qualifiedName)}`
      : path === activePath && links.has(objectId(op)) ? `process:${links.get(objectId(op))}`
        : objectId(op) ? `object:${path}:${objectId(op)}` : `operation:${index}`;
    if (!groups.has(key)) groups.set(key, { key, operations: [], dependencies: new Set(), createdIds: new Set() });
    const group = groups.get(key); group.operations.push(op); if (creates(op)) group.createdIds.add(objectId(op));
  });
  const processOwners = new Map([...groups.values()].filter(group => group.key.startsWith('process:')).map(group => [group.key.slice(8), group.key]));
  for (const group of groups.values()) for (const op of group.operations) {
    const dependency = processOwners.get(op.diagramPath); if (dependency && dependency !== group.key) group.dependencies.add(dependency);
  }
  const owners = new Map([...groups.values()].flatMap(group => [...group.createdIds].map(id => [id, group.key])));
  for (const group of groups.values()) for (const op of group.operations) for (const field of ['sourceId', 'targetId', 'parentId', 'attachToId']) {
    const dependency = owners.get(op[field]); if (dependency && dependency !== group.key) group.dependencies.add(dependency);
  }
  const ordered = [], done = new Set();
  while (done.size < groups.size) {
    const next = [...groups.values()].find(g => !done.has(g.key) && [...g.dependencies].every(dep => done.has(dep))) || [...groups.values()].find(g => !done.has(g.key));
    ordered.push(next); done.add(next.key);
  }
  return ordered;
}
export function prepareMagicProposal(proposal, snapshot) {
  if (!proposal || proposal.version !== ASSISTANT_SCHEMA_VERSION || proposal.requestId !== snapshot.requestId || proposal.sourceRevision !== snapshot.sourceRevision || !Array.isArray(proposal.operations) || proposal.operations.length > MAX_OPERATIONS) throw new Error('Drawing identity or revision changed; retry from the saved design');
  // Unsafe envelopes are never made usable by stripping an operation.
  if (proposal.operations.some(op => Object.hasOwn(op, 'xml') || Object.hasOwn(op, 'rawXml') || Object.hasOwn(op, 'path') || (op.diagramPath && (op.diagramPath.startsWith('/') || op.diagramPath.includes('\\') || op.diagramPath.split('/').some(part => !part || part === '.' || part === '..'))) || Object.keys(op.properties || {}).some(key => /^(xml|rawXml|extensionElements|script|conditionExpression|expression|body|password|credential|token|apiKey|secret)$/i.test(key)))) throw new Error('Unsafe drawing rejected; saved design is available for retry');
  try { return { proposal: validateProposal(proposal, snapshot), skipped: [] }; } catch {}
  const skipped = [], valid = { ...proposal, operations: [], warnings: [...(proposal.warnings || [])] };
  const accepted = new Set();
  for (const group of magicDependencyGroups(proposal, snapshot.diagramPath)) {
    if ([...group.dependencies].some(dep => !accepted.has(dep))) { skipped.push({ group: group.key, message: 'Depends on an omitted object' }); continue; }
    const candidate = { ...valid, operations: [...valid.operations, ...group.operations] };
    try { validateProposal(candidate, snapshot); valid.operations = candidate.operations; accepted.add(group.key); }
    catch (error) { skipped.push({ group: group.key, message: error.message }); }
  }
  if (!valid.operations.length && proposal.operations.length) throw new Error('No valid drawing components remain; retry from the saved design');
  if (skipped.length) valid.warnings.push(...skipped.map(item => `${item.group}: ${item.message}. Draft notes are saved.`));
  return { proposal: validateProposal(valid, snapshot), skipped };
}

export async function applyMagicGroups(proposal, activePath, apply, checkpoint = async () => {}) {
  const outcomes = [], applied = new Set();
  for (const group of magicDependencyGroups(proposal, activePath)) {
    if ([...group.dependencies].some(dep => !applied.has(dep))) outcomes.push({ group: group.key, status: 'skipped', message: 'Depends on an object that could not be drawn' });
    else {
      try { await apply({ ...proposal, operations: group.operations }); applied.add(group.key); outcomes.push({ group: group.key, status: 'applied', createdIds: [...group.createdIds] }); }
      catch (error) {
        outcomes.push({ group: group.key, status: 'failed', message: error.message });
        if (error.rollbackFailed) throw error;
      }
    }
    // Persistence failure stops further mutations. Already applied groups remain recorded/recoverable.
    await checkpoint(outcomes);
  }
  return outcomes;
}

// Read owned BPMN structure without opening tabs or mutating the modeler.
export function ownedBpmnGraph(xml, diagramPath, parser = new DOMParser()) {
  const document = parser.parseFromString(xml, 'application/xml');
  if (document.querySelector('parsererror')) throw new Error('Owned composition could not be read; saved design is retained');
  const nodes = [], flows = [];
  const allowedShapes = new Set(DIAGRAM_OPERATION_REGISTRY.bpmn.shapes.map(shape => shape.type));
  for (const element of document.getElementsByTagName('*')) {
    if (element.namespaceURI !== 'http://www.omg.org/spec/BPMN/20100524/MODEL' || !element.getAttribute('id')) continue;
    const type = `bpmn:${element.localName[0].toUpperCase()}${element.localName.slice(1)}`;
    const value = { id: element.getAttribute('id'), type, label: element.getAttribute('name') || '', name: element.getAttribute('ssw:architecturalName') || null, status: element.getAttribute('ssw:implementationStatus') || 'closed', diagramPath };
    if (['bpmn:SequenceFlow', 'bpmn:MessageFlow', 'bpmn:Association', 'bpmn:DataInputAssociation', 'bpmn:DataOutputAssociation'].includes(type)) {
      value.source = element.getAttribute('sourceRef'); value.target = element.getAttribute('targetRef'); flows.push(value);
    } else if (allowedShapes.has(type)) nodes.push(value);
  }
  return { nodes, flows };
}
