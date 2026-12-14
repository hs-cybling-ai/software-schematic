import { NODE_STATUSES, normalizeNodeStatus } from './core.js';
import { executingNodeRefs } from './live-task-links.js';

export function isStatusEligible(tab, element) {
  return Boolean(tab?.adapter?.isStatusEligible(element));
}

export function statusFor(tab, element) {
  if (tab?.executingSourceIds?.has(element?.id)) return 'in-progress';
  const inherited = tab?.descendantStatuses?.get(element?.id);
  if (inherited === 'in-progress') return inherited;
  const own = normalizeNodeStatus(tab?.nodeStatuses.get(element?.id) || tab?.adapter?.elementStatus(element));
  if (own === 'closed' && inherited === 'open') return inherited;
  return own;
}

// Execution is a transient overlay, never a model edit or completion claim.
export function refreshExecutingNodes(tab, state, now = Date.now()) {
  const next = new Set();
  const executing = executingNodeRefs(state, now);
  for (const ref of executing) {
    const input = state.nodes[ref].input;
    if (input.diagram === tab.path) next.add(input.sourceId);
  }
  // scopeMembers already contains transitive descendants across linked diagrams.
  // Keep this presentation separate from the saved lifecycle/evaluation status.
  const descendants = new Map();
  for (const [ref, node] of Object.entries(state?.nodes || {})) {
    if (node.input.diagram !== tab.path) continue;
    let status;
    for (const child of state.scopeMembers?.[ref] || []) {
      if (child === ref) continue;
      if (executing.has(child)) { status = 'in-progress'; break; }
      if (['open', 'in-progress'].includes(state.nodes[child]?.status)) status = 'open';
    }
    if (status) descendants.set(node.input.sourceId, status);
  }
  const changed = new Set([...(tab.executingSourceIds || []), ...next,
    ...(tab.descendantStatuses?.keys() || []), ...descendants.keys()]);
  tab.executingSourceIds = next;
  tab.descendantStatuses = descendants;
  for (const element of tab.modeler.get('elementRegistry').getAll()) {
    if (changed.has(element.id)) applyNodeStatus(tab, element);
  }
}

function statusElementLabel(tab, element) {
  const adapted = tab?.adapter?.elementLabel(element);
  if (adapted) return adapted;
  const business = element?.businessObject;
  return business?.name || business?.definitionRef?.name || business?.id || business?.$type?.replace(/^[^:]+:/, '') || 'Diagram node';
}

export function applyNodeStatus(tab, element) {
  if (!isStatusEligible(tab, element)) return;
  const canvas = tab.modeler.get('canvas');
  Object.keys(NODE_STATUSES).forEach((status) => canvas.removeMarker(element, `node-status-${status}`));
  const status = statusFor(tab, element);
  const definition = NODE_STATUSES[status];
  canvas.addMarker(element, `node-status-${status}`);
  const gfx = tab.modeler.get('elementRegistry').getGraphics(element);
  gfx?.setAttribute('aria-label', `${statusElementLabel(tab, element)}. ${definition.label}. ${definition.meaning}`);
}

export function hydrateNodeStatuses(tab) {
  if (!tab) return;
  tab.nodeStatuses.clear();
  tab.modeler.get('elementRegistry').getAll().forEach((element) => {
    if (!isStatusEligible(tab, element)) return;
    const status = normalizeNodeStatus(tab.adapter.elementStatus(element));
    if (status !== 'closed') tab.nodeStatuses.set(element.id, status);
    applyNodeStatus(tab, element);
  });
}

export async function importTabXML(tab, xml) {
  const imported = await tab.adapter.importXML(xml);
  hydrateNodeStatuses(tab);
  return imported;
}

// External completion metadata must not replace local diagram edits.
export async function refreshCompletedTab(tab, { isDirty, loadDocument, acceptDocument }) {
  if (isDirty()) return { refreshed: false };
  const document = await loadDocument();
  if (isDirty()) return { refreshed: false };
  const canvas = tab.modeler.get('canvas');
  const view = canvas.viewbox();
  const selection = tab.modeler.get('selection');
  const ids = selection.get().map((element) => element.id);
  acceptDocument(document);
  await importTabXML(tab, document.content);
  canvas.viewbox(view);
  const elements = ids.map((id) => tab.modeler.get('elementRegistry').get(id)).filter(Boolean);
  selection.select(elements);
  return { refreshed: true, selection: elements };
}
