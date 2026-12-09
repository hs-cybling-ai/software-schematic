import { conflictReapplyContent } from './core.js';
import { httpError } from './http-error.js';
import { createInspectorTabs } from './inspector-tabs.js';
import { resolvePlanTarget, centerPlanTarget } from './build-plan.js';
import { createLiveTaskPanel } from './live-task-panel.js';
import 'bpmn-js/dist/assets/diagram-js.css';
import 'bpmn-js/dist/assets/bpmn-font/css/bpmn.css';
import MarkdownIt from 'markdown-it';
import DOMPurify from 'dompurify';
import mermaid from 'mermaid';
import { createIcons, ArrowUp, BookOpen, ExternalLink, Maximize2, Minimize2, PencilLine, Sparkles, Square, X } from 'lucide';
import { architecturalName, cmmnFolderForPackageName, cmmnPathForPackageName, compositionBreadcrumbs, compositionFolderForQualifiedName, compositionIdentity, compositionPathFor, diagramKind, documentationPath, isRootDiagram, mergeMarkdown, NODE_STATUSES, normalizeNodeStatus, owningProcessName, packageNameForCmmnPath, projectDocumentTitle, qualifiedSymbolFor, resolveBpmnElementName, resolveCmmnElementName, RevisionQueue, selectProjectAnchor, validatePackageName, validateQualifiedProcessName } from './core.js';
import { createDiagramAdapter } from './diagram-adapters.ts';
import { approveProposal, assistantComposerIntent, assertRevertRevision, ASSISTANT_SCHEMA_VERSION, buildContextSnapshot, createProposalBeforeState, DIAGRAM_OPERATION_REGISTRY, executeModelerOperation, isAssistantEligible, proposalGroups, stableRevision, validateProposal } from './assistant.js';
import { refreshExecutingNodes, applyNodeStatus, hydrateNodeStatuses, importTabXML, refreshCompletedTab, isStatusEligible as isTabStatusEligible, statusFor } from './status-rendering.js';
import { saveStatusPresentation } from './save-status.js';
import { MagicClient, MAGIC_QUESTION_LIMIT, magicNotes, ownedBpmnGraph, prepareMagicProposal, applyMagicGroups } from './magic.js';
import { ProposalReviews } from './proposal-reviews.js';
import { installReferenceDeletion, openReferenceLibrary } from './reference-deletion.js';
import './styles.css';

const md = new MarkdownIt({ html: false, linkify: true, typographer: true });
const defaultFence = md.renderer.rules.fence;
md.renderer.rules.fence = (tokens, index, options, env, self) => {
  const token = tokens[index];
  if (token.info.trim() === 'mermaid') return `<pre class="mermaid">${md.utils.escapeHtml(token.content)}</pre>`;
  return defaultFence(tokens, index, options, env, self);
};
mermaid.initialize({ startOnLoad: false, theme: 'dark', securityLevel: 'strict', themeVariables: { primaryColor: '#24324a', primaryTextColor: '#eef4ff', lineColor: '#8da2c5', fontFamily: 'Inter, ui-sans-serif, system-ui' } });
const icons = { ArrowUp, BookOpen, ExternalLink, Maximize2, Minimize2, PencilLine, Sparkles, Square, X };
createIcons({ icons });

const $ = (selector) => document.querySelector(selector);
const tabs = new Map();
let activeTab = null;
let selectedElement = null;
let editingMarkdown = false;
let markdownTimer = null;
let graphRefreshTimer = null;
let lastSaveStatusToastKey = null;
let assistantProvider = null;
let assistantCapabilities = null;
let projectAnchorPath = 'main.cmmn';
let activeRevisionConflict = null;
const daemonParams = new URLSearchParams(location.search);
const daemon = {
  projectId: daemonParams.get('projectId'), generation: daemonParams.get('generation'),
  sessionId: globalThis.crypto?.randomUUID?.() || `browser-${Date.now()}`, lastEventId: 0, timer: null,
};
let runtimeProposal = null;
const proposalReviews = new ProposalReviews();
let pendingAssistantReview = null;
let currentBuildRequest = null;
const queue = new RevisionQueue(writeFile, setSaveState);

const DEFAULT_ACTIVITY_WIDTH = 100;
const DEFAULT_NODE_GAP = DEFAULT_ACTIVITY_WIDTH / 2;

function CompositionAutoPlaceProvider(eventBus) {
  eventBus.on('autoPlace', 1500, ({ source, shape }) => {
    const sourceBusiness = source.businessObject;
    const shapeBusiness = shape.businessObject;
    if (!sourceBusiness?.$instanceOf?.('bpmn:FlowNode') || !shapeBusiness?.$instanceOf?.('bpmn:FlowNode')) return;

    return {
      x: source.x + source.width + DEFAULT_NODE_GAP + shape.width / 2,
      y: source.y + source.height / 2,
    };
  });
}
CompositionAutoPlaceProvider.$inject = ['eventBus'];

function CompositionPaletteProvider(palette, canvas, elementFactory, modeling) {
  this.getPaletteEntries = () => ({
    'ai.diagram-assistant': {
      group: 'tools', className: 'ai-assistant-entry', title: 'Suggest changes to the complete diagram',
      action: { click: (event) => window.dispatchEvent(new CustomEvent('ssw:assistant', { detail: { scope: 'diagram', invoker: event.currentTarget || event.target?.closest?.('.entry') || event.target } })) },
    },
    'create.participant-expanded': {
      group: 'collaboration',
      className: 'bpmn-icon-participant',
      title: 'Create pool/participant',
      action: {
        click: createPool,
        dragstart: createPool,
      },
    },
  });

  function createPool(event) {
    event.preventDefault?.();
    event.stopPropagation?.();
    const root = canvas.getRootElement();
    const viewbox = canvas.viewbox();
    const participant = elementFactory.createParticipantShape();
    modeling.createShape(participant, {
      x: viewbox.x + viewbox.width / 2,
      y: viewbox.y + viewbox.height / 2,
    }, root);
    canvas.zoom('fit-viewport');
  }

  // Run after the stock provider so this entry replaces its drop-constrained action.
  palette.registerProvider(500, this);
}
CompositionPaletteProvider.$inject = ['palette', 'canvas', 'elementFactory', 'modeling'];

function AssistantContextPadProvider(contextPad) {
  this.getContextPadEntries = (element) => isAssistantEligible(element) ? {
    'ai.node-assistant': {
      group: 'edit', className: 'ai-assistant-entry', title: `Suggest changes for ${businessLabel(element)}`,
      action: { click: (event) => window.dispatchEvent(new CustomEvent('ssw:assistant', { detail: { scope: 'node', elementId: element.id, invoker: event.currentTarget || event.target?.closest?.('.entry') || event.target } })) },
    },
  } : {};
  if (contextPad.registerProvider.length === 1) contextPad.registerProvider(this);
  else contextPad.registerProvider(500, this);
}
AssistantContextPadProvider.$inject = ['contextPad'];

const compositionPaletteModule = {
  __init__: ['compositionPaletteProvider', 'compositionAutoPlaceProvider', 'assistantContextPadProvider'],
  compositionPaletteProvider: ['type', CompositionPaletteProvider],
  compositionAutoPlaceProvider: ['type', CompositionAutoPlaceProvider],
  assistantContextPadProvider: ['type', AssistantContextPadProvider],
};

function CmmnAssistantPaletteProvider(palette) {
  this.getPaletteEntries = () => ({
    'ai.diagram-assistant': {
      group: 'tools', className: 'ai-assistant-entry', title: 'Suggest changes to the complete business-need diagram',
      action: { click: (event) => window.dispatchEvent(new CustomEvent('ssw:assistant', { detail: { scope: 'diagram', invoker: event.currentTarget || event.target?.closest?.('.entry') || event.target } })) },
    },
  });
  if (palette.registerProvider.length === 1) palette.registerProvider(this);
  else palette.registerProvider(500, this);
}
CmmnAssistantPaletteProvider.$inject = ['palette'];

const cmmnAssistantModule = {
  __init__: ['cmmnAssistantPaletteProvider', 'assistantContextPadProvider'],
  cmmnAssistantPaletteProvider: ['type', CmmnAssistantPaletteProvider],
  assistantContextPadProvider: ['type', AssistantContextPadProvider],
};

async function api(path, options = {}) {
  const response = await fetch(path, options);
  if (!response.ok) {
    throw await httpError(response);
  }
  if (response.status === 204) return null;
  const type = response.headers.get('content-type') || '';
  return type.includes('application/json') ? response.json() : response.text();
}

function runtimePath(path, extra = {}) {
  const query = new URLSearchParams({ ...(daemon.projectId ? { projectId: daemon.projectId } : {}), ...(daemon.generation ? { generation: daemon.generation } : {}), ...extra });
  return `${path}?${query}`;
}

async function publishBrowserSession() {
  if (!daemon) return;
  const documents = Object.fromEntries([...queue.baseRevisions.entries()].filter(([, revision]) => revision && revision !== 'missing'));
  const dirtyDocuments = queue.pendingPaths();
  for (const tab of tabs.values()) if (tab.diagramTimer && !dirtyDocuments.includes(tab.path)) dirtyDocuments.push(tab.path);
  if (markdownTimer && activeTab) dirtyDocuments.push(documentationPath(activeTab.path, activeTab.adapter.elementId(selectedElement)));
  await api(runtimePath('/api/runtime/sessions'), { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({
    protocolVersion: '1.0', sessionId: daemon.sessionId, daemonGeneration: daemon.generation,
    activeDiagram: activeTab?.path || null, selectedEntityRefs: selectedElement?.id ? [selectedElement.id] : [], documents,
    dirtyDocuments: [...new Set(dirtyDocuments)].sort(), lastEventId: daemon.lastEventId, heartbeatEpochMs: Date.now(),
  }) });
}

async function runtimeDecision(kind, diagnostic = null) {
  if (!runtimeProposal) return null;
  const decision = await api(runtimePath(`/api/runtime/proposals/${encodeURIComponent(runtimeProposal.proposalId)}/decisions`), {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ protocolVersion: '1.0', proposalId: runtimeProposal.proposalId, expectedStateRevision: runtimeProposal.stateRevision, sessionId: daemon.sessionId, kind, diagnostic }),
  });
  runtimeProposal = decision;
  return decision;
}

async function reviewRuntimeProposal(record) {
  record = await api(runtimePath(`/api/runtime/proposals/${encodeURIComponent(record.proposalId)}`));
  if (record.state === 'conflicted') {
    showToast(record.diagnostic || 'The saved diagram changed. Ask Codex to submit a replacement proposal.');
    return;
  }
  if (!proposalReviews.claim(record)) return;
  try {
    await openDiagram(record.diagramPath);
    await openAssistant({ scope: 'diagram', invoker: $('#assistant-revert') });
    const snapshot = await currentAssistantSnapshot();
    snapshot.requestId = record.proposalId;
    assistant.snapshot = snapshot;
    assistant.proposal = validateProposal({ version: record.operationRegistryVersion, requestId: record.proposalId, sourceRevision: snapshot.sourceRevision, summary: record.summary, assumptions: record.assumptions, warnings: record.warnings, operations: record.operations }, snapshot);
    runtimeProposal = record;
    renderProposal(assistant.proposal);
    setAssistantPhase('preview');
  } catch (error) { proposalReviews.release(record.proposalId); throw error; }
}

function offerAssistantReview(review) {
  pendingAssistantReview = review;
  $('#assistant-review-pending').classList.remove('hidden');
}

$('#assistant-review-pending').addEventListener('click', async () => {
  const review = pendingAssistantReview;
  if (!review || assistant.phase !== 'closed') return;
  pendingAssistantReview = null;
  $('#assistant-review-pending').classList.add('hidden');
  try { await review(); } catch (error) { offerAssistantReview(review); showToast(error.message); }
});

let liveState = null;
const inspectorTabs = createInspectorTabs($('.inspector'));
async function liveCommand(command) {
  const result = await api(runtimePath('/api/runtime/live-sessions'), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(command) });
  liveState = await api(runtimePath('/api/runtime/live-sessions')); planPanel.update(liveState);
    for (const tab of tabs.values()) refreshExecutingNodes(tab, liveState); return result;
}
const planPanel = createLiveTaskPanel($('#build-plan-panel'), {
  command: liveCommand,
  async navigate(citation) {
    await openDiagram(citation.diagram);
    const target = resolvePlanTarget(activeTab.modeler.get('elementRegistry').getAll(), citation.sourceId);
    if (!target) throw new Error('This node is no longer in the diagram.');
    activeTab.modeler.get('selection').select(target); centerPlanTarget(activeTab.modeler.get('canvas'), target);
  },
});

async function refreshCompletedDiagram(path) {
  const tab = tabs.get(path);
  if (!tab) return;
  const result = await refreshCompletedTab(tab, {
    isDirty: () => Boolean(tab.diagramTimer || queue.pendingPaths().includes(path)),
    loadDocument: () => api(`/api/file?path=${encodeURIComponent(path)}`),
    acceptDocument: (document) => {
      queue.setBaseRevision(path, document.contentRevision);
      queue.setBaseContent(path, document.content);
    },
  });
  if (!result.refreshed) showToast('Build updated node statuses. Save or resolve your diagram edits to refresh them.');
  else if (tab === activeTab) selectedElement = result.selection[0] || null;
}

async function pollRuntime() {
  if (!daemon) return;
  try {
    await publishBrowserSession();
    const text = await api(runtimePath('/api/runtime/events', { after: daemon.lastEventId }));
    for (const block of text.split('\n\n').filter(Boolean)) {
      const id = Number(block.match(/^id: (\d+)/m)?.[1] || 0); const data = block.match(/^data: (.+)$/m)?.[1];
      if (id) daemon.lastEventId = Math.max(daemon.lastEventId, id);
      if (data) { const event = JSON.parse(data); if (event.kind === 'buildNodeStatusChanged' && event.message) await refreshCompletedDiagram(event.message); if (event.kind === 'proposalSubmitted' && event.proposalId) { const record = await api(runtimePath(`/api/runtime/proposals/${encodeURIComponent(event.proposalId)}`)); if (proposalReviews.available(record)) offerAssistantReview(() => reviewRuntimeProposal(record)); } }
    }
    liveState = await api(runtimePath('/api/runtime/live-sessions'));
    planPanel.update(liveState);
    for (const tab of tabs.values()) refreshExecutingNodes(tab, liveState);
    renderBuildStatus(planPanel.current());
  } catch (error) {
    planPanel.offline();
    for (const tab of tabs.values()) refreshExecutingNodes(tab, null);
    if ([400, 401, 403].includes(error.status)) showToast('Software Schematic daemon changed. Save your work and reload this page.');
  } finally { daemon.timer = globalThis.setTimeout(pollRuntime, 1000); }
}

function renderBuildStatus(session) {
  const count = Object.values(session?.tasks || {}).filter((task) => task.state === 'running' && task.attempt?.acknowledged && task.attempt.leaseUntil > Date.now()).length;
  const label = !session ? 'Designing' : session.paused ? 'Paused' : count ? `${count} tasks executing` : 'Waiting for tasks or workers';
  $('#build-status').textContent = label; $('#build-tab-status').textContent = session ? label : '';
  const play = $('#play-build'); const stopping = (count > 0 || session?.nativeProcessCount > 0) && !session?.paused;
  play.dataset.running = String(stopping); play.lastElementChild.textContent = stopping ? 'Stop' : 'Play'; play.firstElementChild.textContent = stopping ? '■' : '▶';
  play.title = stopping ? 'Stop all agents in this session' : 'Start task execution with connected native agents';
}

async function waitForGraphPublication() {
  for (let attempt = 0; attempt < 50; attempt += 1) {
    const status = await api('/api/graph-refresh');
    if (status.status === 'failed' || status.status === 'rejected') throw new Error(status.diagnostic || 'The model could not be published.');
    if (!['queued', 'processing'].includes(status.status)) return status;
    await new Promise((resolve) => globalThis.setTimeout(resolve, 100));
  }
  throw new Error('The model is still publishing. Try Play again in a moment.');
}

$('#play-build').addEventListener('click', async () => {
  if (!daemon) return showToast('Open this project with ./ssw before starting a build.');
  const button = $('#play-build'); button.disabled = true;
  try {
    const session = planPanel.current();
    if (button.dataset.running === 'true' && session) { await liveCommand({ action: 'execute', sessionId: session.id, running: false }); renderBuildStatus(planPanel.current()); return; }
    if (session) {
      const selectedScope = selectedElement && activeTab ? Object.values(liveState?.nodes || {}).find((n) => n.input.diagram === activeTab.path && (n.input.sourceId === selectedElement.id || n.input.sourceId === selectedElement.businessObject?.definitionRef?.id)) : null;
      await liveCommand({ action: 'execute', sessionId: session.id, running: true, ...(selectedScope ? { scopeRef: selectedScope.input.id } : {}) }); renderBuildStatus(planPanel.current()); return;
    }
    for (const tab of tabs.values()) await flushDiagram(tab);
    await flushMarkdown();
    await queue.waitForAll();
    await publishBrowserSession();
    await waitForGraphPublication();
    liveState = await api(runtimePath('/api/runtime/live-sessions'));
    const node = Object.values(liveState.nodes).find((n) => n.input.diagram === activeTab.path && (selectedElement ? n.input.sourceId === selectedElement.id : /definitions|process|case/i.test(n.input.sourceId)));
    if (!node) throw new Error('Select a node or pool to attach to the live session.');
    const current = planPanel.current();
    // Browser-created sessions have their own stable identity; never impersonate another chat.
    let chatId = sessionStorage.getItem('ssw-live-chat');
    if (!chatId) { chatId = crypto.randomUUID(); sessionStorage.setItem('ssw-live-chat', chatId); }
    await liveCommand({ action: 'start', chatId: current?.chatId || chatId, name: current?.name || node.input.label, scopeRef: node.input.id });
    await liveCommand({ action: 'execute', sessionId: planPanel.current().id, running: true, scopeRef: node.input.id });
    renderBuildStatus(planPanel.current());
    inspectorTabs.select('build-tab');
    showToast('Live session attached. Open nodes are evaluated by connected workers.');
  } catch (error) { showToast(error.message); }
  finally { button.disabled = false; }
});

async function readFile(path, optional = false) {
  try {
    const document = await api(`/api/file?path=${encodeURIComponent(path)}`);
    queue.setBaseRevision(path, document.contentRevision);
    queue.setBaseContent(path, document.content);
    return document.content;
  }
  catch (error) {
    if (optional && error.status === 404) { queue.setBaseRevision(path, 'missing'); return ''; }
    throw error;
  }
}

function writeFile(path, content, revision, expectedRevision) {
  return api('/api/file', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path, content, revision, expectedRevision }) });
}

async function pollGraphRefresh() {
  graphRefreshTimer = null;
  try {
    const [graphRefresh, embedding] = await Promise.all([
      api('/api/graph-refresh'),
      api('/api/embedding-status'),
    ]);
    setSaveState('saved', { graphRefresh, embedding });
  } catch (error) {
    setSaveState('saved', { graphRefresh: { status: 'notRunning', diagnostic: error.message } });
  }
}

function scheduleGraphRefreshPoll() {
  if (graphRefreshTimer) return;
  graphRefreshTimer = globalThis.setTimeout(pollGraphRefresh, 400);
}

function setSaveState(state, detail) {
  const control = $('#save-status');
  const presentation = saveStatusPresentation(state, detail);
  if (presentation.title) control.title = presentation.title;
  else control.removeAttribute('title');
  if (presentation.poll) scheduleGraphRefreshPoll();
  if (state === 'pending') lastSaveStatusToastKey = null;
  if (state === 'failed' && detail?.code === 'revisionConflict') {
    showRevisionConflict(detail).catch((error) => showToast(error.message));
  } else if (presentation.toast && presentation.toastKey !== lastSaveStatusToastKey) {
    lastSaveStatusToastKey = presentation.toastKey;
    showToast(presentation.toast);
  }
  control.className = `save-status ${presentation.displayState}`;
  control.lastElementChild.textContent = presentation.label;
}

async function showRevisionConflict(error) {
  activeRevisionConflict = error;
  $('#revision-conflict-detail').textContent = `${error.path} was updated after this editor loaded it. Your local work is preserved; reload the durable version or explicitly reapply your local version.`;
  $('#revision-conflict-preview').classList.add('hidden');
  $('#conflict-reapply').disabled = false;
  $('#conflict-reapply').textContent = 'Reapply local changes';
  if (error.path.endsWith('.md') && typeof error.baseContent === 'string') {
    const current = await api(`/api/file?path=${encodeURIComponent(error.path)}`);
    const merge = mergeMarkdown(error.baseContent, error.localContent, current.content);
    Object.assign(error, { currentContent: current.content, currentRevision: current.contentRevision, mergedContent: merge.content });
    if (merge.status === 'conflict') {
      $('#revision-conflict-detail').textContent = `${error.path} has overlapping Markdown edits. Local work is preserved; reload current content or resolve the overlap manually.`;
      $('#conflict-reapply').disabled = true;
    } else {
      $('#revision-conflict-preview').textContent = merge.content;
      $('#revision-conflict-preview').classList.remove('hidden');
      $('#conflict-reapply').textContent = merge.status === 'merged' ? 'Apply merged preview' : 'Apply preview';
    }
  }
  $('#revision-conflict').classList.remove('hidden');
}

function closeRevisionConflict() {
  activeRevisionConflict = null;
  $('#revision-conflict').classList.add('hidden');
  $('#revision-conflict-preview').textContent = '';
}

async function reloadConflictedDocument() {
  const conflict = activeRevisionConflict;
  if (!conflict) return;
  const content = await readFile(conflict.path);
  if (conflict.path.endsWith('.bpmn') || conflict.path.endsWith('.cmmn')) {
    const tab = tabs.get(conflict.path);
    if (tab) await importTabXML(tab, content);
  } else if (activeTab && documentationPath(activeTab.path, activeTab.adapter.elementId(selectedElement)) === conflict.path) {
    $('#markdown-source').value = content;
    await renderMarkdown(content);
  }
  closeRevisionConflict();
  setSaveState('saved');
}

async function reapplyConflictedDocument() {
  const conflict = activeRevisionConflict;
  if (!conflict) return;
  const content = conflictReapplyContent(conflict);
  if (conflict.currentRevision && conflict.path.endsWith('.md') && typeof conflict.mergedContent === 'string') {
    queue.setBaseRevision(conflict.path, conflict.currentRevision);
    queue.setBaseContent(conflict.path, conflict.currentContent);
    await queue.enqueue(conflict.path, content);
  } else {
    await readFile(conflict.path);
    await queue.enqueue(conflict.path, content);
  }
  closeRevisionConflict();
}

$('#conflict-reload').addEventListener('click', () => reloadConflictedDocument().catch((error) => showToast(error.message)));
$('#conflict-reapply').addEventListener('click', () => reapplyConflictedDocument().catch((error) => showToast(error.message)));

function showToast(message) {
  const toast = $('#toast');
  toast.textContent = message;
  toast.classList.remove('hidden');
  clearTimeout(showToast.timer);
  showToast.timer = setTimeout(() => toast.classList.add('hidden'), 4800);
}

function replaceIcon(button, name) {
  button.innerHTML = `<i data-lucide="${name}"></i>`;
  createIcons({ icons });
}

function isStatusEligible(element, tab = activeTab) {
  return isTabStatusEligible(tab, element);
}

function businessLabel(element, tab = activeTab) {
  const adapted = tab?.adapter?.elementLabel(element);
  if (adapted) return adapted;
  const business = element?.businessObject;
  return business?.name || business?.definitionRef?.name || business?.id || business?.$type?.replace(/^[^:]+:/, '') || 'Diagram node';
}

function enhanceAssistantEntries(container) {
  container.querySelectorAll('.ai-assistant-entry').forEach((entry) => {
    entry.setAttribute('role', 'button');
    entry.setAttribute('tabindex', '0');
    entry.setAttribute('aria-label', entry.title || 'AI diagram assistant');
    if (entry.dataset.keyboardReady) return;
    entry.dataset.keyboardReady = 'true';
    entry.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); entry.click(); }
    });
  });
}

async function openDiagram(path, originPath = null) {
  if (tabs.has(path)) {
    const existing = tabs.get(path);
    if (originPath && !existing.originPath) existing.originPath = originPath;
    return activateTab(existing);
  }
  const xml = await readFile(path);
  const container = document.createElement('div');
  container.className = 'diagram-canvas hidden';
  container.dataset.path = path;
  $('#canvases').append(container);
  let adapter;
  let imported;
  try {
    adapter = await createDiagramAdapter(path, container, { bpmn: [compositionPaletteModule], cmmn: [cmmnAssistantModule] });
    imported = await adapter.importXML(xml);
  } catch (error) {
    adapter?.destroy();
    container.remove();
    throw new Error(`Could not open ${path}: ${error.message}`);
  }
  const modeler = adapter.modeler;
  if (imported?.warnings?.length) showToast(`Opened with ${imported.warnings.length} CMMN import warning${imported.warnings.length === 1 ? '' : 's'}`);
  enhanceAssistantEntries(container);
  const tabElement = document.createElement('div');
  tabElement.className = 'tab';
  const tabButton = document.createElement('button');
  tabButton.className = 'tab-select';
  tabButton.type = 'button';
  tabButton.role = 'tab';
  const identity = compositionIdentity(path);
  tabButton.title = identity.displayPath;
  tabButton.innerHTML = `<span class="tab-dot"></span><span>${identity.name}</span>`;
  tabButton.addEventListener('click', () => activateTab(tab));
  tabElement.append(tabButton);
  const tab = { path, adapter, modeler, container, tabElement, tabButton, nodeStatuses: new Map(), diagramTimer: null, originPath };
  hydrateNodeStatuses(tab);
  refreshExecutingNodes(tab, liveState);
  if (!isRootDiagram(path)) {
    const closeButton = document.createElement('button');
    closeButton.className = 'tab-close';
    closeButton.type = 'button';
    closeButton.title = `Close ${identity.name}`;
    closeButton.setAttribute('aria-label', `Close ${identity.name}`);
    closeButton.innerHTML = '<i data-lucide="x"></i>';
    closeButton.addEventListener('click', (event) => { event.stopPropagation(); closeTab(tab); });
    tabElement.append(closeButton);
    tab.closeButton = closeButton;
  }
  $('#tabs').append(tabElement);
  createIcons({ icons });
  tabs.set(path, tab);

  const eventBus = modeler.get('eventBus');
  eventBus.on('contextPad.open', () => globalThis.requestAnimationFrame(() => enhanceAssistantEntries(container)));
  container.addEventListener('click', (event) => {
    const button = event.target.closest?.('.bjs-drilldown');
    if (!button) return;
    const elementId = button.closest('.djs-overlays')?.dataset.containerId;
    const element = elementId ? modeler.get('elementRegistry').get(elementId) : null;
    if (!element || !adapter.isComposable(element)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    openElementComposition(element);
  }, true);
  eventBus.on('selection.changed', ({ newSelection }) => { if (activeTab === tab) { selectElement(newSelection[0] || null); planPanel.selectedNode(tab.path, newSelection[0]?.id, newSelection[0]?.businessObject?.definitionRef?.id); } });
  installReferenceDeletion(tab, { api, flushAll: flushAllDeletionEdits, reconcile: reconcileReferenceDeletion, showError: showToast, manual: () => assistant.phase !== 'applying', historyChanged: syncHistoryControls });
  eventBus.on('commandStack.changed', () => {
    syncHistoryControls();
    if (!tab.deletionBusy) scheduleDiagramSave(tab);
    if (activeTab === tab) $('#element-label').value = selectedElement ? tab.adapter.elementLabel(selectedElement) : '';
  });
  eventBus.on('element.dblclick', 5000, (event) => {
    const { element } = event;
    if (adapter.isComposable(element)) {
      event.preventDefault();
      event.stopPropagation();
      openElementComposition(element);
    }
  });
  return activateTab(tab);
}

async function activateTab(tab) {
  if (activeTab === tab) return;
  for (const item of tabs.values()) {
    item.container.classList.toggle('hidden', item !== tab);
    item.tabElement.classList.toggle('active', item === tab);
    item.tabButton.setAttribute('aria-selected', item === tab ? 'true' : 'false');
  }
  activeTab = tab;
  syncHistoryControls();
  selectedElement = null;
  $('#return-to-anchor')?.classList.toggle('hidden', !tab.originPath || !tabs.has(tab.originPath));
  renderBreadcrumbs(tab.path);
  tab.modeler.get('canvas').resized();
  tab.modeler.get('canvas').zoom('fit-viewport');
  await updateInspector();
}

async function closeTab(tab) {
  if (!tab || isRootDiagram(tab.path) || !tabs.has(tab.path)) return false;
  const ordered = [...tabs.values()];
  const index = ordered.indexOf(tab);
  const wasActive = activeTab === tab;
  try {
    await flushDiagram(tab);
    if (wasActive) await flushMarkdown();
  } catch (error) {
    showToast(`Could not close ${compositionIdentity(tab.path).name}: ${error.message}`);
    return false;
  }
  tabs.delete(tab.path);
  clearTimeout(tab.diagramTimer);
  tab.nodeStatuses.clear();
  tab.adapter.destroy();
  tab.container.remove();
  tab.tabElement.remove();
  if (wasActive) {
    activeTab = null;
    selectedElement = null;
    const next = ordered[index + 1] || ordered[index - 1] || tabs.get(projectAnchorPath);
    if (next && next !== tab) await activateTab(next);
  }
  return true;
}

async function discardTab(tab) {
  if (!tab || isRootDiagram(tab.path) || !tabs.has(tab.path)) return false;
  const ordered = [...tabs.values()];
  const index = ordered.indexOf(tab);
  const wasActive = activeTab === tab;
  tabs.delete(tab.path);
  clearTimeout(tab.diagramTimer);
  tab.nodeStatuses.clear();
  tab.adapter.destroy();
  tab.container.remove();
  tab.tabElement.remove();
  if (wasActive) {
    activeTab = null;
    selectedElement = null;
    const next = ordered[index + 1] || ordered[index - 1] || tabs.get(projectAnchorPath);
    if (next && next !== tab) await activateTab(next);
  }
  return true;
}

async function reloadTabsAfterProcessRename(oldQualifiedName, newQualifiedName) {
  const oldPath = `${compositionFolderForQualifiedName(oldQualifiedName)}/main.bpmn`;
  const newPath = `${compositionFolderForQualifiedName(newQualifiedName)}/main.bpmn`;
  const renamed = tabs.get(oldPath);
  if (renamed) {
    tabs.delete(oldPath);
    renamed.path = newPath;
    renamed.container.dataset.path = newPath;
    const identity = compositionIdentity(newPath);
    renamed.tabButton.title = identity.displayPath;
    renamed.tabButton.querySelector('span:last-child').textContent = identity.name;
    tabs.set(newPath, renamed);
  }
  for (const tab of tabs.values()) {
    const xml = await readFile(tab.path);
    await importTabXML(tab, xml);
  }
  if (activeTab) renderBreadcrumbs(activeTab.path);
}

function renderBreadcrumbs(diagramPath) {
  const container = $('#breadcrumbs');
  container.replaceChildren();
  const items = compositionBreadcrumbs(diagramPath, projectAnchorPath);
  items.forEach((item, index) => {
    if (index > 0) {
      const separator = document.createElement('span');
      separator.className = 'breadcrumb-separator';
      separator.textContent = '/';
      separator.setAttribute('aria-hidden', 'true');
      container.append(separator);
    }
    const crumb = document.createElement('button');
    crumb.type = 'button';
    crumb.className = 'breadcrumb';
    crumb.textContent = item.name;
    if (index === items.length - 1) {
      crumb.classList.add('current');
      crumb.setAttribute('aria-current', 'page');
    } else {
      crumb.addEventListener('click', () => openDiagram(item.diagramPath));
    }
    container.append(crumb);
  });
}

function selectElement(element) {
  if (activeTab) planPanel.selectedNode(activeTab.path, element?.id, element?.businessObject?.definitionRef?.id);
  selectedElement = element;
  for (const control of document.querySelectorAll('[data-build-bump]')) control.setAttribute('aria-pressed', 'false');
  updateInspector().catch((error) => showToast(error.message));
}

async function updateInspector() {
  if (!activeTab) return;
  const business = selectedElement?.businessObject;
  const elementId = activeTab.adapter.elementId(selectedElement);
  const elementLabel = activeTab.adapter.elementLabel(selectedElement);
  const identity = compositionIdentity(activeTab.path);
  $('#element-id').value = elementId;
  $('#element-label').value = selectedElement ? elementLabel : '';
  $('#element-type').value = selectedElement ? activeTab.adapter.displayType(selectedElement) : activeTab.adapter.kind === 'cmmn' ? 'CMMN Package' : 'Diagram';
  const childDiagram = !selectedElement && !isRootDiagram(activeTab.path);
  const nameEligible = childDiagram || Boolean(selectedElement && activeTab.adapter.isSelectable(selectedElement));
  $('#element-name-field').classList.toggle('hidden', !nameEligible);
  const diagramQualifiedName = childDiagram ? (activeTab.adapter.kind === 'cmmn' ? packageNameForCmmnPath(activeTab.path) : owningProcessName(activeTab.path)) : '';
  $('#element-name').value = childDiagram ? diagramQualifiedName : activeTab.adapter.elementName(selectedElement);
  const elementName = activeTab.adapter.elementName(selectedElement);
  const docPath = documentationPath(activeTab.path, elementId);
  $('#documentation-title').textContent = elementLabel || elementId || identity.name;
  const composable = activeTab.adapter.isComposable(selectedElement) && Boolean(elementName) && !elementName.includes('#');
  $('#open-composition').classList.toggle('hidden', !composable);
  $('#element-name').disabled = !nameEligible;
  $('#element-id').disabled = !selectedElement;
  $('#element-label').disabled = false;
  $('#element-label').readOnly = !selectedElement;
  const statusEligible = isStatusEligible(selectedElement);
  $('#node-status-field').classList.toggle('hidden', !statusEligible);
  if (statusEligible) {
    const status = statusFor(activeTab, selectedElement);
    $('#node-status').value = status;
    $('#node-status-meaning').textContent = NODE_STATUSES[status].meaning;
    applyNodeStatus(activeTab, selectedElement);
  }
  const markdown = await readFile(docPath, true);
  $('#markdown-source').value = markdown;
  await renderMarkdown(markdown);
  await renderImplementationContract(docPath, markdown, Boolean(selectedElement));
}

async function renderMarkdown(source) {
  $('#markdown-rendered').innerHTML = DOMPurify.sanitize(md.render(source));
  try { await mermaid.run({ nodes: $('#markdown-rendered').querySelectorAll('.mermaid') }); }
  catch (error) { showToast(`Mermaid: ${error.message}`); }
}

async function renderImplementationContract(logicalPath, logicalMarkdown, hasSelection) {
  const section = $('#implementation-contract');
  section.classList.add('hidden');
  $('#implementation-contract-body').replaceChildren();
  $('#contract-drift').textContent = '';
  if (!hasSelection || !logicalPath.endsWith('.md')) return;
  const contractPath = logicalPath.replace(/\.md$/, '-contract.md');
  const physical = await readFile(contractPath, true);
  if (!physical) return;
  const marker = '<!-- software-schematic-contract\n';
  const endMarker = '\n-->\n\n';
  if (!physical.startsWith(marker) || !physical.includes(endMarker)) return;
  const body = physical.slice(physical.indexOf(endMarker, marker.length) + endMarker.length);
  const differs = body.trim() !== logicalMarkdown.trim();
  $('#contract-drift').textContent = differs ? 'Differs from logical design' : 'Matches logical design';
  $('#implementation-contract-body').innerHTML = DOMPurify.sanitize(md.render(body));
  section.classList.remove('hidden');
  try { await mermaid.run({ nodes: $('#implementation-contract-body').querySelectorAll('.mermaid') }); } catch {}
}

function scheduleDiagramSave(tab = activeTab) {
  if (!tab) return;
  clearTimeout(tab.diagramTimer);
  setSaveState('pending');
  tab.diagramTimer = setTimeout(() => flushDiagram(tab).catch((error) => setSaveState('failed', error)), 450);
}

async function flushDiagram(tab) {
  if (!tab) return;
  if (tab.diagramTimer) {
    clearTimeout(tab.diagramTimer);
    tab.diagramTimer = null;
    const { xml } = await tab.adapter.saveXML({ format: true });
    await queue.enqueue(tab.path, xml);
  }
  await queue.waitFor(tab.path);
}

function scheduleMarkdownSave() {
  clearTimeout(markdownTimer);
  setSaveState('pending');
  markdownTimer = setTimeout(() => flushMarkdown().catch((error) => setSaveState('failed', error)), 500);
}

async function flushMarkdown() {
  clearTimeout(markdownTimer);
  markdownTimer = null;
  const path = activeTab ? documentationPath(activeTab.path, activeTab.adapter.elementId(selectedElement)) : '';
  if (!path) return;
  await queue.enqueue(path, $('#markdown-source').value);
}

async function updateBusinessProperty(property, value) {
  if (!selectedElement) return;
  if (property === 'name') activeTab.adapter.updateLabel(selectedElement, value || undefined);
  else if (property === 'id') activeTab.adapter.updateId(selectedElement, value);
  else activeTab.modeler.get('modeling').updateProperties(selectedElement, { [property]: value || undefined });
}

const magicPath = (path) => daemon ? runtimePath(path) : path;
let magic = new MagicClient(api, magicPath);
const assistant = { scope: null, element: null, invoker: null, controller: null, snapshot: null, proposal: null, submissionId: null, repairToken: null, diagnostics: [], lastBeforeState: null, turns: [], invocationId: null, phase: 'closed' };

function renderAssistantTranscript() {
  const transcript = $('#assistant-transcript');
  transcript.replaceChildren();
  let latestAssistantIndex = -1;
  assistant.turns.forEach((turn, index) => { if (turn.role === 'assistant') latestAssistantIndex = index; });
  assistant.turns.forEach((turn, index) => {
    const item = document.createElement('article');
    item.className = 'assistant-turn';
    item.dataset.role = turn.role;
    const label = document.createElement('span');
    label.className = 'assistant-turn-label';
    label.textContent = turn.role === 'user' ? 'You' : turn.role === 'proposalSummary' ? 'Previous suggestion' : 'Design assistant';
    const message = document.createElement('p');
    message.className = 'assistant-turn-message';
    message.textContent = turn.text;
    item.append(label, message);
    if (index === latestAssistantIndex && index === assistant.turns.length - 1 && assistant.phase === 'interview' && !assistant.proposal) {
      const actions = document.createElement('div');
      actions.className = 'assistant-response-actions';
      const suggest = document.createElement('button');
      suggest.id = 'assistant-suggest';
      suggest.type = 'button';
      suggest.className = 'assistant-response-action';
      suggest.title = 'Generate structured updates from this conversation';
      suggest.innerHTML = '<i data-lucide="sparkles"></i><span>Draw now</span>';
      actions.append(suggest);
      item.append(actions);
    }
    transcript.append(item);
  });
  if (assistant.phase === 'requestingInterview') {
    const thinking = document.createElement('div');
    thinking.className = 'assistant-turn assistant-thinking';
    thinking.dataset.role = 'assistant';
    thinking.textContent = 'Design assistant is responding…';
    transcript.append(thinking);
  }
  createIcons({ icons });
  const thread = $('#assistant-thread');
  thread.scrollTop = thread.scrollHeight;
}

function assistantError(message = '') {
  const control = $('#assistant-error');
  control.replaceChildren();
  control.textContent = message;
  control.classList.toggle('hidden', !message);
}

function renderAssistantRepairError(result) {
  const control = $('#assistant-error');
  control.replaceChildren();
  const title = document.createElement('strong');
  title.textContent = 'The suggestion needs repair';
  const list = document.createElement('ul');
  for (const diagnostic of result.diagnostics || []) {
    const item = document.createElement('li');
    item.textContent = diagnostic.message;
    list.append(item);
  }
  const actions = document.createElement('div');
  actions.className = 'assistant-error-actions';
  if (result.canRepair && result.repairToken) {
    const fix = document.createElement('button');
    fix.id = 'assistant-fix-suggestion';
    fix.type = 'button';
    fix.className = 'primary-button';
    fix.textContent = 'Fix suggestion';
    actions.append(fix);
  }
  const continueButton = document.createElement('button');
  continueButton.id = 'assistant-continue-after-error';
  continueButton.type = 'button';
  continueButton.className = 'secondary-button';
  continueButton.textContent = 'Refine changes';
  actions.append(continueButton);
  control.append(title, list, actions);
  control.classList.remove('hidden');
  control.focus?.();
}

function syncAssistantComposer() {
  $('#assistant-recover').classList.toggle('hidden', !assistant.recoveryBlocked);
  const busy = ['opening', 'capturing', 'requestingInterview', 'requestingSuggestion', 'repairing', 'applying'].includes(assistant.phase);
  $('#assistant-progress').textContent = `${magic.session?.questionCount || 0}/${MAGIC_QUESTION_LIMIT} questions · ${assistant.saveStatus || 'Saved locally'}`;
  $('#assistant-draw').disabled = busy || !magic.session?.turns.some(turn => turn.role === 'user') || !assistantProvider || assistant.recoveryBlocked;
  $('#assistant-fresh').disabled = busy || (!magic.session && !magic.scope) || assistant.recoveryBlocked;
  $('#assistant-export').disabled = !magic.session && !magic.scope && !$('#assistant-prompt').value;

  const interviewing = assistant.phase === 'interview' && !assistant.recoveryBlocked;
  const stopping = ['requestingInterview', 'requestingSuggestion', 'repairing'].includes(assistant.phase);
  const prompt = $('#assistant-prompt');
  const submit = $('#assistant-submit');
  prompt.disabled = !assistantProvider || (!interviewing && !stopping);
  submit.dataset.mode = stopping ? 'stop' : 'send';
  submit.title = stopping ? 'Stop generating' : 'Send message';
  submit.setAttribute('aria-label', submit.title);
  submit.disabled = stopping ? false : (!assistantProvider || !interviewing || !prompt.value.trim());
  replaceIcon(submit, stopping ? 'square' : 'arrow-up');
}

function setAssistantPhase(phase) {
  assistant.phase = phase;
  $('#assistant-transcript').setAttribute('aria-busy', String(phase === 'requestingInterview' || phase === 'requestingSuggestion' || phase === 'repairing'));
  syncAssistantComposer();
  renderAssistantTranscript();
}

function resetAssistantInvocation() {
  assistant.controller?.abort();
  assistant.controller = null;
  assistant.scope = null;
  assistant.element = null;
  assistant.snapshot = null;
  assistant.proposal = null;
  assistant.submissionId = null;
  assistant.repairToken = null;
  assistant.diagnostics = [];
  assistant.turns = [];
  assistant.invocationId = null;
  assistant.phase = 'closed';
  magic.session = null;
  assistant.saveStatus = '';
  assistant.recoveryBlocked = false;
  renderAssistantTranscript();
  renderProposal(null);
}

async function discardExternalProposal() {
  if (runtimeProposal) {
    if (runtimeProposal.state === 'awaitingReview') await runtimeDecision('reject');
    runtimeProposal = null;
  }
  await dismissSubmittedProposal();
}

async function closeAssistant({ discardExternal = true } = {}) {
  if (assistant.phase === 'applying') { assistantError('Drawing is being applied; close will be available when it finishes.'); return; }
  if (assistant.phase === 'capturing') { assistantError('Saving your answer; close will be available when the checkpoint finishes.'); return; }
  assistant.controller?.abort();
  if (magic.pending || (!magic.session && $('#assistant-prompt').value.trim())) { assistantError('This input has not been saved. Retry sending or export notes before closing.'); return; }
  if (magic.session) {
    try { await magic.refresh(); if ($('#assistant-prompt').value) await magic.update('draft', { text: $('#assistant-prompt').value }); await magic.update('suspend'); }
    catch (error) { assistant.saveStatus = 'Save failed'; assistantError(`Design could not be saved: ${error.message}. Export notes before closing.`); syncAssistantComposer(); return; }
  }
  await discardAssistantRepair();
  if (discardExternal) await discardExternalProposal();
  $('#assistant-modal').classList.add('hidden');
  const invoker = assistant.invoker;
  resetAssistantInvocation();
  assistant.invoker = null;
  invoker?.focus?.();
}

async function openAssistant({ scope, elementId, invoker }) {
  if (assistant.phase !== 'closed') { await closeAssistant(); if (assistant.phase !== 'closed') return; }
  assistant.controller?.abort();
  if (assistant.submissionId || runtimeProposal) await discardExternalProposal();
  magic = new MagicClient(api, magicPath);
  const element = elementId ? activeTab?.modeler.get('elementRegistry').get(elementId) : null;
  if (scope === 'node' && !isAssistantEligible(element)) return;
  assistant.scope = scope;
  assistant.element = element;
  assistant.invoker = invoker || document.activeElement;
  assistant.saveStatus = 'Opening saved design…';
  assistant.invocationId = globalThis.crypto?.randomUUID?.() || `invocation-${Date.now()}`;
  const invocationId = assistant.invocationId;
  const invocationTab = activeTab;
  assistant.snapshot = null;
  assistant.proposal = null;
  assistant.submissionId = null;
  assistant.repairToken = null;
  assistant.diagnostics = [];
  assistant.turns = [];
  assistantError();
  renderAssistantTranscript();
  renderProposal(null);
  $('#assistant-prompt').value = '';
  $('#assistant-scope').textContent = scope === 'node'
    ? `Node: ${businessLabel(element)} in ${compositionIdentity(activeTab.path).displayPath}`
    : scope === 'edge'
      ? `Edge: ${businessLabel(element)} in ${compositionIdentity(activeTab.path).displayPath}`
      : `Complete diagram: ${compositionIdentity(activeTab.path).displayPath}`;
  $('#assistant-disclosure').textContent = assistantProvider
    ? `Provider: ${assistantProvider}. It receives active diagram structure and relevant Markdown. No credential is sent to the browser.`
    : 'Assistant not configured. Run ./ssw auth login in this project, then restart SSW.';
  $('#assistant-modal').classList.remove('hidden');
  setAssistantPhase('opening');
  try {
    const snapshot = await currentAssistantSnapshot({ scope, element, tab: invocationTab });
    if (assistant.invocationId !== invocationId) return;
    assistant.snapshot = snapshot;
    const session = await magic.open(snapshot);
    if (assistant.invocationId !== invocationId) return;
    assistant.turns = session.turns;
    $('#assistant-prompt').value = session.draftInput || '';
    assistant.saveStatus = 'Saved locally';
    // Interrupted application must be reconciled before accepting further mutations.
    assistant.recoveryBlocked = session.phase === 'applying';
    if (assistant.recoveryBlocked) {
      setAssistantPhase('repairableError');
      assistantError('Drawing was interrupted during application. Saved notes and before-state are retained. Reload the diagram and recover the interrupted group before drawing again.');
    } else if (session.proposal && session.sourceRevision === snapshot.sourceRevision && session.phase === 'preview') {
      snapshot.requestId = session.proposal.requestId;
      try { assistant.proposal = prepareMagicProposal(session.proposal, snapshot).proposal; renderProposal(assistant.proposal); setAssistantPhase('preview'); }
      catch (error) { setAssistantPhase('interview'); assistantError(error.message); }
    } else {
      setAssistantPhase('interview');
      if (session.turns.length) showToast('Resumed saved design for this object');
    }
    $('#assistant-prompt').focus();
  } catch (error) {
    if (assistant.invocationId !== invocationId) return;
    assistant.saveStatus = 'Saved context unavailable';
    assistantError(error.message);
    setAssistantPhase('interview');
  }
}

async function reviewSubmittedProposal(submission) {
  const snapshot = { ...submission.request.snapshot, requestId: submission.request.requestId };
  await openDiagram(snapshot.diagramPath);
  const primaryElementId = snapshot.primaryElementId || snapshot.primaryNodeId || snapshot.primaryEdgeId || null;
  if (primaryElementId && !activeTab.modeler.get('elementRegistry').get(primaryElementId)) {
    throw new Error(`Chat proposal target is no longer present: ${primaryElementId}`);
  }
  const scope = snapshot.primaryElementKind || (snapshot.primaryNodeId ? 'node' : snapshot.primaryEdgeId ? 'edge' : 'diagram');
  await openAssistant({ scope, elementId: primaryElementId, invoker: $('#assistant-revert') });
  assistant.snapshot = snapshot;
  assistant.proposal = validateProposal(submission.proposal, snapshot);
  assistant.submissionId = submission.request.requestId;
  renderProposal(assistant.proposal);
  setAssistantPhase('preview');
}

async function dismissSubmittedProposal() {
  if (!assistant.submissionId) return;
  await api('/api/assistant/inbox-dismissals', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ requestId: assistant.submissionId }),
  });
  assistant.submissionId = null;
}

async function discardAssistantRepair() {
  if (!assistant.repairToken) return;
  const repairToken = assistant.repairToken;
  assistant.repairToken = null;
  assistant.diagnostics = [];
  try {
    await api('/api/assistant/repair-dismissals', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ repairToken }),
    });
  } catch {}
}

window.addEventListener('ssw:assistant', (event) => openAssistant(event.detail).catch((error) => assistantError(error.message)));
$('#assistant-close').addEventListener('click', () => closeAssistant().catch((error) => assistantError(error.message)));
$('#assistant-modal').addEventListener('click', (event) => { if (event.target === $('#assistant-modal')) closeAssistant().catch((error) => assistantError(error.message)); });
document.addEventListener('keydown', (event) => { if (event.key === 'Escape' && !$('#assistant-modal').classList.contains('hidden')) closeAssistant().catch((error) => assistantError(error.message)); });

async function currentAssistantSnapshot({ scope = assistant.scope, element = assistant.element, tab = activeTab } = {}) {
  await flushDiagram(tab);
  await flushMarkdown();
  const diagramDoc = documentationPath(tab.path);
  const elementDoc = element ? documentationPath(tab.path, element.id) : '';
  const snapshot = await buildContextSnapshot({
    scope, tab, primaryElement: element,
    diagramMarkdown: await readFile(diagramDoc, true),
    nodeMarkdown: scope === 'node' && elementDoc ? await readFile(elementDoc, true) : '',
    edgeMarkdown: scope === 'edge' && elementDoc ? await readFile(elementDoc, true) : '',
    flush: async () => {},
  });
  const references = snapshot.graph.nodes.filter(node => node.name && !node.name.includes('#') && ['bpmn:CallActivity', 'bpmn:SubProcess', 'cmmn:ProcessTask'].includes(node.type) && (scope === 'diagram' || node.id === element?.id));
  snapshot.ownedDiagrams = [];
  for (const node of references) {
    let path;
    try { path = `${compositionFolderForQualifiedName(node.name)}/main.bpmn`; } catch { continue; }
    if (snapshot.ownedDiagrams.some(owned => owned.diagramPath === path)) continue;
    if (tabs.has(path)) await flushDiagram(tabs.get(path));
    const xml = await readFile(path, true);
    if (!xml) continue;
    const graph = ownedBpmnGraph(xml, path);
    snapshot.ownedDiagrams.push({ diagramPath: path, graph });
    for (const field of ['nodes', 'flows']) for (const item of graph[field]) if (!snapshot.graph[field].some(existing => existing.id === item.id)) snapshot.graph[field].push(item);
  }
  delete snapshot.sourceRevision;
  if (new TextEncoder().encode(JSON.stringify(snapshot)).length > 256 * 1024) throw new Error('Owned diagram context exceeds the assistant limit; export notes and refine a smaller scope');
  snapshot.sourceRevision = stableRevision(snapshot);
  return snapshot;
}

function renderProposal(proposal) {
  const preview = $('#assistant-preview');
  preview.replaceChildren();
  if (!proposal) {
    preview.classList.add('hidden');
    return;
  }
  const title = document.createElement('h3');
  title.id = 'assistant-preview-title';
  title.textContent = 'Suggested updates';
  preview.append(title);
  const summary = document.createElement('p');
  summary.className = 'assistant-preview-summary';
  summary.textContent = proposal.summary || 'Review the suggested changes below.';
  preview.append(summary);
  for (const [path, descriptions] of proposalGroups(proposal)) {
    const heading = document.createElement('h4'); heading.textContent = path; preview.append(heading);
    const list = document.createElement('ul');
    descriptions.forEach((description) => { const item = document.createElement('li'); item.textContent = description; list.append(item); });
    preview.append(list);
  }
  for (const [label, values] of [['Assumptions', proposal.assumptions], ['Warnings', proposal.warnings]]) {
    if (!values?.length) continue;
    const heading = document.createElement('h4'); heading.textContent = label; preview.append(heading);
    const list = document.createElement('ul'); values.forEach((value) => { const item = document.createElement('li'); item.textContent = value; list.append(item); }); preview.append(list);
  }
  const actions = document.createElement('footer');
  actions.className = 'assistant-preview-actions';
  const continueButton = document.createElement('button');
  continueButton.id = 'assistant-continue';
  continueButton.type = 'button';
  continueButton.className = 'secondary-button';
  continueButton.textContent = 'Refine changes';
  const approvalNote = document.createElement('p');
  approvalNote.textContent = 'Review and approve the named-node change outline in your controller chat. Approval there updates the saved diagram.';
  actions.append(continueButton, approvalNote);
  preview.append(actions);
  preview.classList.remove('hidden');
  const thread = $('#assistant-thread');
  thread.scrollTop = thread.scrollHeight;
}

function showMagicFailure(error) {
  assistant.saveStatus = magic.pending ? 'Save failed — input retained' : 'Saved design available';
  setAssistantPhase('interview');
  assistantError(`${error.message}. Retry drawing or export your saved notes.`);
}

async function runMagicGeneration({ draw = false } = {}) {
  if (!magic.session || assistant.recoveryBlocked) return;
  const invocationId = assistant.invocationId;
  const client = magic;
  setAssistantPhase(draw ? 'requestingSuggestion' : 'requestingInterview'); assistantError();
  const controller = new AbortController(); assistant.controller?.abort(); assistant.controller = controller;
  const timeout = setTimeout(() => controller.abort(), 135000);
  try {
    const snapshot = await currentAssistantSnapshot();
    if (assistant.invocationId !== invocationId || controller.signal.aborted) return;
    const session = await client.generate(snapshot, { draw, signal: controller.signal });
    if (assistant.invocationId !== invocationId || controller.signal.aborted) return;
    assistant.snapshot = snapshot;
    assistant.turns = session.turns;
    assistant.saveStatus = 'Saved locally';
    if (session.proposal) {
      snapshot.requestId = session.proposal.requestId;
      const prepared = prepareMagicProposal(session.proposal, snapshot);
      if (prepared.skipped.length) await client.update('preview', { proposal: prepared.proposal });
      assistant.proposal = prepared.proposal;
      setAssistantPhase('preview'); renderProposal(assistant.proposal);
    } else {
      setAssistantPhase('interview');
      if (session.phase === 'recoverableError') assistantError(session.diagnostics.map(d => d.message).join('\n') + '\nRetry drawing or export your saved notes.');
    }
  } catch (error) {
    if (assistant.invocationId !== invocationId || assistant.controller !== controller) return;
    try { await client.refresh(); assistant.turns = client.session.turns; } catch {}
    if (assistant.invocationId !== invocationId || assistant.controller !== controller) return;
    showMagicFailure(error.name === 'AbortError' ? new Error('Drawing stopped; your accepted design is saved') : error);
  } finally {
    clearTimeout(timeout);
    if (assistant.controller === controller) { assistant.controller = null; syncAssistantComposer(); }
  }
}

async function submitAssistantTurn() {
  if (assistant.phase !== 'interview' || assistant.recoveryBlocked) return;
  const prompt = $('#assistant-prompt').value.trim();
  if (!prompt) return assistantError('Describe the design you want to draw.');
  const invocationId = assistant.invocationId;
  setAssistantPhase('capturing'); assistant.saveStatus = 'Saving…'; syncAssistantComposer();
  try {
    if (!magic.session) await magic.open(assistant.snapshot || await currentAssistantSnapshot());
    const session = await magic.answer(prompt);
    if (assistant.invocationId !== invocationId) return;
    assistant.turns = session.turns;
    $('#assistant-prompt').value = '';
    assistant.saveStatus = 'Saved locally';
    await runMagicGeneration({ draw: session.questionCount >= MAGIC_QUESTION_LIMIT });
  } catch (error) { if (assistant.invocationId === invocationId) showMagicFailure(error); }
}

async function stopAssistantResponse() {
  if (!['requestingInterview', 'requestingSuggestion', 'repairing'].includes(assistant.phase)) return;
  const controller = assistant.controller;
  const invocationId = assistant.invocationId;
  const client = magic;
  controller?.abort();
  if (assistant.controller === controller) assistant.controller = null;
  try { await client.refresh(); await client.update('suspend'); } catch (error) { if (assistant.invocationId === invocationId) assistantError(error.message); }
  if (assistant.invocationId !== invocationId) return;
  setAssistantPhase('interview'); $('#assistant-prompt').focus();
}

$('#assistant-submit').addEventListener('click', () => {
  if (['requestingInterview', 'requestingSuggestion', 'repairing'].includes(assistant.phase)) stopAssistantResponse().catch(showMagicFailure);
  else submitAssistantTurn().catch((error) => assistantError(error.message));
});

$('#assistant-prompt').addEventListener('input', syncAssistantComposer);
$('#assistant-prompt').addEventListener('keydown', (event) => {
  const intent = assistantComposerIntent(event, event.currentTarget.value, assistant.phase);
  if (intent === 'send') {
    event.preventDefault();
    submitAssistantTurn().catch((error) => assistantError(error.message));
  } else if (intent === 'empty') event.preventDefault();
});

async function requestAssistantSuggestion() {
  if (!['interview', 'repairableError', 'preview'].includes(assistant.phase)) return;
  if (!magic.session?.turns.some(turn => turn.role === 'user')) return;
  if (assistant.proposal) { await magic.update('continue'); assistant.proposal = null; renderProposal(null); }
  await runMagicGeneration({ draw: true });
}

async function fixAssistantSuggestion() {
  if (assistant.phase !== 'repairableError' || !assistant.repairToken) return;
  setAssistantPhase('repairing');
  assistantError();
  const controller = new AbortController();
  assistant.controller?.abort();
  assistant.controller = controller;
  try {
    const snapshot = await currentAssistantSnapshot();
    snapshot.requestId = assistant.snapshot.requestId;
    const result = await api(`/api/assistant/repairs/${encodeURIComponent(assistant.repairToken)}`, {
      method: 'POST', headers: { 'content-type': 'application/json' }, signal: controller.signal,
      body: JSON.stringify({ snapshot }),
    });
    if (assistant.controller !== controller || controller.signal.aborted) return;
    assistant.snapshot = snapshot;
    if (!result.proposal) {
      assistant.repairToken = result.repairToken || null;
      assistant.diagnostics = result.diagnostics || [];
      setAssistantPhase('repairableError');
      renderAssistantRepairError(result);
      return;
    }
    assistant.repairToken = null;
    assistant.diagnostics = [];
    assistant.proposal = validateProposal(result.proposal, snapshot);
    setAssistantPhase('preview');
    renderProposal(assistant.proposal);
  } catch (error) {
    if (error.name !== 'AbortError') assistantError(error.message);
    if (!controller.signal.aborted) setAssistantPhase('interview');
  } finally { if (assistant.controller === controller) assistant.controller = null; }
}

async function continueAfterRepairError() {
  if (assistant.phase !== 'repairableError') return;
  const summary = assistant.diagnostics.map((diagnostic) => diagnostic.message).join('\n').slice(0, 16 * 1024);
  if (summary) assistant.turns.push({ role: 'proposalSummary', text: `Rejected suggestion diagnostics:\n${summary}` });
  await discardAssistantRepair();
  assistantError();
  setAssistantPhase('interview');
  $('#assistant-prompt').focus();
}

$('#assistant-error').addEventListener('click', (event) => {
  const button = event.target.closest('button');
  if (button?.id === 'assistant-fix-suggestion') fixAssistantSuggestion().catch((error) => assistantError(error.message));
  else if (button?.id === 'assistant-continue-after-error') continueAfterRepairError().catch((error) => assistantError(error.message));
});

async function continueAssistantInterview() {
  if (!assistant.proposal) return;
  const previous = assistant.proposal;
  try {
    await discardExternalProposal();
    if (magic.session) { const session = await magic.update('continue'); assistant.turns = session.turns; }
    else assistant.turns.push({ role: 'proposalSummary', text: previous.summary || 'Previous suggestion' });
    assistant.snapshot = await currentAssistantSnapshot();
    assistant.proposal = null; renderProposal(null); setAssistantPhase('interview');
    $('#assistant-prompt').focus();
  } catch (error) { assistantError(error.message); setAssistantPhase('preview'); }
}

$('#assistant-draw').addEventListener('click', () => requestAssistantSuggestion().catch(showMagicFailure));
$('#assistant-export').addEventListener('click', async () => {
  let notes = magicNotes(magic.session, $('#assistant-prompt').value || magic.pending);
  if (!magic.session && magic.scope) { try { notes = await magic.exportNotes() + '\n' + notes; } catch (error) { assistantError(`Stored notes could not be read: ${error.message}. Pending input is included in this export.`); } }
  const url = URL.createObjectURL(new Blob([notes], { type: 'text/markdown' }));
  const link = document.createElement('a'); link.href = url; link.download = 'diagram-design-notes.md'; link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
});
$('#assistant-recover').addEventListener('click', async () => {
  try {
    const saved = await magic.refresh();
    if (saved.recovery) {
      const before = { ...saved.recovery, diagrams: new Map(saved.recovery.diagrams), documents: new Map(saved.recovery.documents) };
      for (const [path] of before.diagrams) if (!tabs.has(path)) await openDiagram(path);
      await rollbackAssistantChange(before, { requireUnchanged: false });
    }
    await magic.update('recovered'); assistant.recoveryBlocked = false;
    assistant.snapshot = await currentAssistantSnapshot();
    setAssistantPhase('interview'); assistantError('Interrupted drawing recovered. Retry drawing from your saved notes.');
  } catch (error) { assistantError(`Recovery could not finish: ${error.message}. Export notes before retrying.`); }
});
$('#assistant-fresh').addEventListener('click', async () => {
  try {
    const session = await magic.fresh(await currentAssistantSnapshot());
    assistant.turns = session.turns; assistant.proposal = null; renderProposal(null); assistantError();
    assistant.saveStatus = 'Saved locally'; setAssistantPhase('interview'); $('#assistant-prompt').focus();
  } catch (error) { showMagicFailure(error); }
});

$('#assistant-thread').addEventListener('click', (event) => {
  const button = event.target.closest('button');
  if (button?.id === 'assistant-suggest') requestAssistantSuggestion().catch((error) => assistantError(error.message));
  else if (button?.id === 'assistant-continue') continueAssistantInterview().catch((error) => assistantError(error.message));
  else if (button?.id === 'assistant-approve') approveAssistantChanges(button).catch((error) => assistantError(error.message));
});

async function applyAssistantProposal(proposal) {
  const before = createProposalBeforeState(assistant.snapshot.sourceRevision);
  const diagramPaths = new Set([activeTab.path, ...proposal.operations.map((op) => op.diagramPath).filter(Boolean)]);
  for (const path of diagramPaths) {
    const tab = tabs.get(path);
    if (tab) before.diagrams.set(path, (await tab.adapter.saveXML({ format: true })).xml);
    else { const xml = await readFile(path, true); if (xml) before.diagrams.set(path, xml); }
  }
  const markdownOps = proposal.operations.filter((op) => ['replace_diagram_markdown', 'replace_node_markdown', 'replace_edge_markdown'].includes(op.type));
  for (const operation of markdownOps) {
    const path = operation.path || (operation.type === 'replace_node_markdown' ? documentationPath(operation.diagramPath, operation.nodeId) : operation.type === 'replace_edge_markdown' ? documentationPath(operation.diagramPath, operation.edgeId) : documentationPath(operation.diagramPath));
    const content = await readFile(path, true);
    before.documents.set(path, { content, existed: queue.baseRevision(path) !== 'missing' });
  }
  let mutationsStarted = false;
  try {
    if (magic.session && !assistant.submissionId && !runtimeProposal) {
      before.schematicRevision = (await api('/api/schematic-revision')).revision;
      await magic.update('before', { recovery: serializableBeforeState(before) });
    }
    mutationsStarted = true;
    for (const operation of proposal.operations.filter((op) => op.type === 'create_process' || op.type === 'open_process')) {
      if (magic.session && !assistant.submissionId && !runtimeProposal && operation.type === 'create_process') {
        const diagramPath = `${compositionFolderForQualifiedName(operation.qualifiedName)}/main.bpmn`;
        if (!before.diagrams.has(diagramPath)) {
          before.createdCompositions.push({ qualifiedName: operation.qualifiedName, diagramPath, revision: null });
          await magic.update('before', { recovery: serializableBeforeState(before) });
        }
      }
      const result = await api('/api/compositions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ kind: 'bpmn', qualified_name: operation.qualifiedName }) });
      const wasOpen = tabs.has(result.diagram);
      await openDiagram(result.diagram);
      if (result.created) await readFile(result.documentation);
      if (!wasOpen) before.openedTabs.push(result.diagram);
      if (!before.diagrams.has(result.diagram)) before.diagrams.set(result.diagram, result.created ? null : (await tabs.get(result.diagram).adapter.saveXML({ format: true })).xml);
      if (!result.created) before.createdCompositions = before.createdCompositions.filter(item => item.diagramPath !== result.diagram);
      if (result.created && !before.createdCompositions.some(item => item.diagramPath === result.diagram)) before.createdCompositions.push({ qualifiedName: operation.qualifiedName, diagramPath: result.diagram, revision: null });
    }
    for (const operation of proposal.operations) {
      if (['create_process', 'open_process'].includes(operation.type)) continue;
      const targetPath = operation.diagramPath || assistant.snapshot.diagramPath;
      const tab = tabs.get(targetPath);
      if (!tab) throw new Error(`Assistant operation targets an unopened diagram: ${targetPath}`);
      if (operation.type === 'rename_process') {
        for (const openTab of tabs.values()) await flushDiagram(openTab);
        await api('/api/process-renames', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ old_qualified_name: operation.oldQualifiedName, new_qualified_name: operation.newQualifiedName }) });
        before.processRenames.push({ oldQualifiedName: operation.oldQualifiedName, newQualifiedName: operation.newQualifiedName });
        await reloadTabsAfterProcessRename(operation.oldQualifiedName, operation.newQualifiedName);
      }
      else if (executeModelerOperation(operation, tab, { renderStatus: applyNodeStatus })) {}
      else if (operation.type === 'replace_diagram_markdown' || operation.type === 'replace_node_markdown' || operation.type === 'replace_edge_markdown') {
        const path = operation.path || (operation.type === 'replace_node_markdown' ? documentationPath(operation.diagramPath, operation.nodeId) : operation.type === 'replace_edge_markdown' ? documentationPath(operation.diagramPath, operation.edgeId) : documentationPath(operation.diagramPath));
        await queue.enqueue(path, operation.markdown);
      }
      else throw new Error(`No editor executor is registered for ${operation.type}`);
    }
    for (const tab of tabs.values()) if (diagramPaths.has(tab.path) || before.diagrams.has(tab.path)) await flushDiagram(tab);
    for (const composition of before.createdCompositions) {
      const result = await api('/api/composition-revisions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ qualified_name: composition.qualifiedName }) });
      composition.revision = result.revision;
    }
    before.schematicRevision = (await api('/api/schematic-revision')).revision;
    assistant.lastBeforeState = before;
    $('#assistant-revert').classList.remove('hidden');
    return before;
  } catch (error) {
    try { if (mutationsStarted) await rollbackAssistantChange(before, { requireUnchanged: false }); }
    catch (rollbackError) { error.rollbackFailed = true; assistant.recoveryBlocked = true; error.message = `${error.message}; rollback also failed: ${rollbackError.message}`; }
    throw error;
  }
}

function isCreatedCompositionPath(path, before) {
  return before.createdCompositions.some(({ qualifiedName }) => {
    const folder = compositionFolderForQualifiedName(qualifiedName);
    return path === folder || path.startsWith(`${folder}/`);
  });
}

async function rollbackAssistantChange(before, { requireUnchanged = true } = {}) {
  for (const tab of tabs.values()) await flushDiagram(tab);
  await flushMarkdown();

  let currentRevision = (await api('/api/schematic-revision')).revision;
  if (requireUnchanged) assertRevertRevision(before.schematicRevision, currentRevision);

  for (const rename of [...before.processRenames].reverse()) {
    await api('/api/process-renames', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        old_qualified_name: rename.newQualifiedName,
        new_qualified_name: rename.oldQualifiedName,
        expected_revision: currentRevision,
      }),
    });
    await reloadTabsAfterProcessRename(rename.newQualifiedName, rename.oldQualifiedName);
    currentRevision = (await api('/api/schematic-revision')).revision;
  }

  for (const [path, xml] of before.diagrams) {
    if (!xml || isCreatedCompositionPath(path, before) || !tabs.has(path)) continue;
    await importTabXML(tabs.get(path), xml);
    await queue.enqueue(path, xml);
  }
  for (const [path, document] of before.documents) {
    if (isCreatedCompositionPath(path, before)) continue;
    if (document.existed) {
      await queue.enqueue(path, document.content);
    } else if (queue.baseRevision(path) !== 'missing') {
      await api('/api/file-deletes', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ path, expectedRevision: queue.baseRevision(path) }),
      });
      queue.forget(path);
    }
  }

  for (const composition of [...before.createdCompositions].reverse()) {
    if (!await readFile(composition.diagramPath, true)) continue;
    const current = await api('/api/composition-revisions', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ qualified_name: composition.qualifiedName }),
    });
    await api('/api/composition-reverts', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ qualified_name: composition.qualifiedName, expected_revision: current.revision }),
    });
    await discardTab(tabs.get(composition.diagramPath));
    queue.forget(composition.diagramPath);
  }
  for (const path of before.openedTabs) {
    if (!isCreatedCompositionPath(path, before)) await discardTab(tabs.get(path));
  }
}

function serializableBeforeState(before) {
  return { ...before, diagrams: [...before.diagrams], documents: [...before.documents] };
}
function mergeBeforeStates(states) {
  const merged = createProposalBeforeState(assistant.snapshot.sourceRevision);
  for (const before of states) {
    for (const [path, content] of before.diagrams) if (!merged.diagrams.has(path)) merged.diagrams.set(path, content);
    for (const [path, content] of before.documents) if (!merged.documents.has(path)) merged.documents.set(path, content);
    merged.createdCompositions.push(...before.createdCompositions); merged.openedTabs.push(...before.openedTabs); merged.processRenames.push(...before.processRenames);
    merged.schematicRevision = before.schematicRevision;
  }
  return merged;
}

async function approveAssistantChanges(button) {
  if (assistant.phase !== 'preview' || !assistant.proposal || assistant.recoveryBlocked) return;
  setAssistantPhase('applying');
  button.disabled = true; assistantError();
  const states = [];
  let started = false;
  try {
    const current = await currentAssistantSnapshot();
    const approval = approveProposal(assistant.proposal, assistant.snapshot, current.sourceRevision);
    if (runtimeProposal) await runtimeDecision('approve');
    if (magic.session && !assistant.submissionId && !runtimeProposal) {
      await magic.update('apply'); started = true; setAssistantPhase('applying');
      const outcomes = await applyMagicGroups(approval.proposal, assistant.snapshot.diagramPath,
        async group => { states.push(await applyAssistantProposal(group)); },
        async outcomes => { await magic.update('progress', { outcomes }); });
      if (states.length) assistant.lastBeforeState = mergeBeforeStates(states);
      await magic.update('outcome', { outcomes });
      setAssistantPhase('applied');
      const failed = outcomes.filter(o => o.status !== 'applied');
      await updateInspector();
      await closeAssistant({ discardExternal: false });
      showToast(failed.length ? `${states.length} groups drawn; ${failed.length} groups skipped. Draft notes are saved for retry.` : 'Assistant changes applied. Use Revert assistant change if needed.');
    } else {
      await applyAssistantProposal(approval.proposal);
      if (runtimeProposal) { for (let index = 0; index < 4; index += 1) await runtimeDecision('applied'); runtimeProposal = null; }
      setAssistantPhase('applied');
      await dismissSubmittedProposal(); await updateInspector(); await closeAssistant({ discardExternal: false }); showToast('Assistant changes applied. Use Revert assistant change if needed.');
    }
  } catch (error) {
    if (states.length) assistant.lastBeforeState = mergeBeforeStates(states);
    if (runtimeProposal) { try { await runtimeDecision('failed', error.message); } catch {} }
    if (started && !assistant.recoveryBlocked) { try { await magic.update('failed', { text: error.message }); } catch { assistant.recoveryBlocked = true; } }
    assistant.proposal = null; renderProposal(null);
    setAssistantPhase('interview'); assistantError(`${error.message}. Saved notes are retained.`);
  } finally { button.disabled = false; syncAssistantComposer(); }
}

$('#assistant-revert').addEventListener('click', async () => {
  const before = assistant.lastBeforeState;
  if (!before) return;
  try {
    await rollbackAssistantChange(before);
    assistant.lastBeforeState = null;
    $('#assistant-revert').classList.add('hidden');
    await updateInspector();
    showToast('Assistant change reverted');
  } catch (error) { showToast(`Could not revert assistant change: ${error.message}`); }
});

$('#element-label').addEventListener('input', (event) => updateBusinessProperty('name', event.target.value));

function validateAuthoredElementName(tab, element, value) {
  const authoredName = String(value || '').trim();
  const reusable = tab.adapter.isComposable(element);
  if (tab.adapter.kind === 'cmmn') {
    if (['cmmn:Case', 'cmmn:CasePlanModel', 'cmmn:CaseTask'].includes(tab.adapter.businessType(element))) return validatePackageName(authoredName);
    resolveCmmnElementName(authoredName, { packageName: tab.adapter.diagramName(tab.path, element), reusable });
  } else {
    resolveBpmnElementName(authoredName, { diagramPath: tab.path, reusable });
  }
  return authoredName;
}

$('#element-name').addEventListener('input', (event) => {
  if (!activeTab || !selectedElement) return;
  try {
    const authoredName = validateAuthoredElementName(activeTab, selectedElement, event.target.value);
    if (authoredName !== activeTab.adapter.elementName(selectedElement)) activeTab.adapter.updateName(selectedElement, authoredName);
  } catch {}
});

$('#element-name').addEventListener('change', async (event) => {
  const business = selectedElement?.businessObject;
  if (!business && activeTab && !isRootDiagram(activeTab.path)) {
    const isCmmn = activeTab.adapter.kind === 'cmmn';
    const oldQualifiedName = isCmmn ? packageNameForCmmnPath(activeTab.path) : owningProcessName(activeTab.path);
    try {
      const newQualifiedName = isCmmn ? validatePackageName(event.target.value) : validateQualifiedProcessName(event.target.value);
      const approved = globalThis.confirm(`Rename ${oldQualifiedName} to ${newQualifiedName}? This also renames its ${isCmmn ? 'package' : 'composition'} folder and local references.`);
      if (!approved) { event.target.value = oldQualifiedName; return; }
      for (const tab of tabs.values()) await flushDiagram(tab);
      await api(isCmmn ? '/api/package-renames' : '/api/process-renames', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(isCmmn ? { old_package_name: oldQualifiedName, new_package_name: newQualifiedName } : { old_qualified_name: oldQualifiedName, new_qualified_name: newQualifiedName }) });
      const oldFolder = isCmmn ? cmmnFolderForPackageName(oldQualifiedName) : compositionFolderForQualifiedName(oldQualifiedName);
      const newFolder = isCmmn ? cmmnFolderForPackageName(newQualifiedName) : compositionFolderForQualifiedName(newQualifiedName);
      const affectedTabs = [...tabs.values()].filter((tab) => tab.path === `${oldFolder}/main.${isCmmn ? 'cmmn' : 'bpmn'}` || (isCmmn && tab.path.startsWith(`${oldFolder}/`)));
      for (const tab of affectedTabs) {
        const oldPath = tab.path;
        const newPath = oldPath.startsWith(`${oldFolder}/`) ? `${newFolder}/${oldPath.slice(oldFolder.length + 1)}` : oldPath;
        tabs.delete(oldPath);
        tab.path = newPath;
        tab.container.dataset.path = newPath;
        await importTabXML(tab, await readFile(newPath));
        tabs.set(newPath, tab);
        const identity = compositionIdentity(newPath);
        tab.tabButton.title = identity.displayPath;
        tab.tabButton.querySelector('span:last-child').textContent = identity.name;
      }
      renderBreadcrumbs(activeTab.path);
      await updateInspector();
      showToast(`Renamed ${isCmmn ? 'package' : 'process'} to ${newQualifiedName}`);
    } catch (error) {
      event.target.value = oldQualifiedName;
      showToast(error.message);
    }
    return;
  }
  if (!business) return;
  const previous = activeTab.adapter.elementName(selectedElement);
  try {
    const authoredName = validateAuthoredElementName(activeTab, selectedElement, event.target.value);
    if (authoredName !== previous) activeTab.adapter.updateName(selectedElement, authoredName);
    await updateInspector();
  } catch (error) {
    event.target.value = previous;
    showToast(error.message);
  }
});
$('#element-id').addEventListener('change', async (event) => {
  const oldId = activeTab?.adapter?.elementId(selectedElement);
  const newId = event.target.value.trim();
  if (!oldId || newId === oldId) return;
  if (!/^[A-Za-z0-9_-]+$/.test(newId)) return showToast('IDs may contain letters, digits, underscore, and hyphen');
  try {
    const nodeStatus = normalizeNodeStatus(activeTab?.nodeStatuses.get(oldId));
    await api('/api/rename-documentation', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ diagram_path: activeTab.path, old_id: oldId, new_id: newId }) });
    await updateBusinessProperty('id', newId);
    if (nodeStatus !== 'closed') {
      activeTab.nodeStatuses.delete(oldId);
      activeTab.nodeStatuses.set(newId, nodeStatus);
    }
    await updateInspector();
  } catch (error) { event.target.value = oldId; showToast(error.message); }
});
$('#node-status').addEventListener('change', (event) => {
  if (!activeTab || !isStatusEligible(selectedElement, activeTab)) return;
  const status = normalizeNodeStatus(event.target.value);
  if (status === 'closed') activeTab.nodeStatuses.delete(selectedElement.id);
  else activeTab.nodeStatuses.set(selectedElement.id, status);
  activeTab.adapter.updateStatus(selectedElement, status);
  $('#node-status-meaning').textContent = NODE_STATUSES[status].meaning;
  applyNodeStatus(activeTab, selectedElement);
});

async function openElementComposition(element = selectedElement) {
  try {
    const originPath = activeTab.path;
    if (!activeTab?.adapter.isComposable(element)) return;
    const packageNode = activeTab.adapter.kind === 'cmmn' && activeTab.adapter.businessType(element) === 'cmmn:CaseTask';
    if (!activeTab.adapter.elementName(element)) {
      const name = packageNode ? await requestCmmnPackageName() : await requestProcessName(element);
      if (packageNode && name) activeTab.adapter.updateName(element, name);
      if (!name) return;
    }
    if (packageNode) {
      const packageName = validatePackageName(activeTab.adapter.elementName(element));
      const targetPath = cmmnPathForPackageName(packageName);
      if (targetPath === originPath) return;
      await flushDiagram(activeTab);
      const result = await api('/api/compositions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ kind: 'cmmn', package_name: packageName }) });
      await openDiagram(result.diagram, originPath);
      return;
    }
    const qualifiedName = activeTab.adapter.kind === 'cmmn'
      ? resolveCmmnElementName(activeTab.adapter.elementName(element), { packageName: activeTab.adapter.diagramName(activeTab.path, element), reusable: true })
      : (compositionPathFor(element, activeTab.path), qualifiedSymbolFor(element, { diagramPath: activeTab.path }));
    const result = await api('/api/compositions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ kind: 'bpmn', qualified_name: qualifiedName }) });
    await openDiagram(result.diagram, activeTab.adapter.kind === 'cmmn' ? originPath : null);
  } catch (error) { showToast(error.message); }
}

$('#open-composition').addEventListener('click', () => openElementComposition());

let pendingProcessName = null;
function closeProcessNameDialog(value = null) {
  $('#process-name-modal').classList.add('hidden');
  const pending = pendingProcessName;
  pendingProcessName = null;
  pending?.resolve(value);
}

function requestProcessName(element) {
  if (!element?.businessObject || !activeTab?.adapter?.isComposable(element)) return Promise.resolve(null);
  if (pendingProcessName) closeProcessNameDialog();
  $('#process-name-modal .eyebrow').textContent = activeTab.adapter.kind === 'cmmn' ? 'Need-to-design link' : 'Reusable subprocess';
  $('#process-name-title').textContent = 'Name this process';
  $('#process-name-modal p').textContent = 'Enter a short process Name to inherit this diagram package, or enter a fully qualified Name to target another package.';
  $('#process-name-form button[type="submit"]').textContent = 'Open process';
  $('#process-name-input').value = '';
  $('#process-name-input').placeholder = 'Process';
  $('#process-name-error').textContent = '';
  $('#process-name-error').classList.add('hidden');
  $('#process-name-modal').classList.remove('hidden');
  globalThis.requestAnimationFrame(() => $('#process-name-input').focus());
  return new Promise((resolve) => { pendingProcessName = { element, adapter: activeTab.adapter, diagramPath: activeTab.path, resolve }; });
}

function requestCmmnPackageName() {
  if (pendingProcessName) closeProcessNameDialog();
  $('#process-name-modal .eyebrow').textContent = 'Business anchor';
  $('#process-name-title').textContent = 'Name this CMMN package';
  $('#process-name-modal p').textContent = 'Enter a dot-separated package Name for this external Case Task. Its child document is stored as main.cmmn in that package folder.';
  $('#process-name-form button[type="submit"]').textContent = 'Open CMMN anchor';
  $('#process-name-input').value = '';
  $('#process-name-input').placeholder = 'package.subpackage';
  $('#process-name-error').textContent = '';
  $('#process-name-error').classList.add('hidden');
  $('#process-name-modal').classList.remove('hidden');
  globalThis.requestAnimationFrame(() => $('#process-name-input').focus());
  return new Promise((resolve) => { pendingProcessName = { mode: 'cmmn-package', resolve }; });
}

$('#process-name-form').addEventListener('submit', (event) => {
  event.preventDefault();
  if (!pendingProcessName) return;
  try {
    const name = $('#process-name-input').value.trim();
    if (pendingProcessName.mode === 'cmmn-package') validatePackageName(name);
    else if (pendingProcessName.adapter?.kind === 'cmmn') resolveCmmnElementName(name, { packageName: pendingProcessName.adapter.diagramName(pendingProcessName.diagramPath, pendingProcessName.element), reusable: true });
    else resolveBpmnElementName(name, { diagramPath: pendingProcessName.diagramPath, reusable: true });
    pendingProcessName.adapter?.updateName(pendingProcessName.element, name);
    closeProcessNameDialog(name);
  } catch (error) {
    $('#process-name-error').textContent = error.message;
    $('#process-name-error').classList.remove('hidden');
  }
});
$('#process-name-cancel').addEventListener('click', () => closeProcessNameDialog());
$('#process-name-modal').addEventListener('click', (event) => { if (event.target === $('#process-name-modal')) closeProcessNameDialog(); });
document.addEventListener('keydown', (event) => { if (event.key === 'Escape' && !$('#process-name-modal').classList.contains('hidden')) closeProcessNameDialog(); });

function ensureCmmnPackageNode(anchor, packageName) {
  const modeler = anchor.modeler;
  const elements = modeler.get('elementRegistry').getAll();
  const existing = elements.find((element) =>
    !element.labelTarget && anchor.adapter.businessType(element) === 'cmmn:CaseTask' && anchor.adapter.elementName(element) === packageName);
  if (existing) return existing;
  const parent = elements.find((element) => !element.labelTarget && anchor.adapter.businessType(element) === 'cmmn:CasePlanModel');
  if (!parent) throw new Error('The main CMMN requires an inline case to hold package links');
  const shape = modeler.get('elementFactory').createPlanItemShape('cmmn:CaseTask');
  const siblings = elements.filter((element) => element.parent === parent && !element.labelTarget && !element.waypoints);
  const x = Math.max(parent.x + 40, ...siblings.map((element) => element.x + element.width + 30));
  const y = parent.y + 70;
  if (x + shape.width + 30 > parent.x + parent.width || y + shape.height + 30 > parent.y + parent.height) {
    modeler.get('modeling').resizeShape(parent, { x: parent.x, y: parent.y, width: Math.max(parent.width, x + shape.width + 30 - parent.x), height: Math.max(parent.height, y + shape.height + 30 - parent.y) });
  }
  const node = modeler.get('modeling').createShape(shape, { x: x + shape.width / 2, y: y + shape.height / 2 }, parent);
  anchor.adapter.updateName(node, packageName);
  anchor.adapter.updateLabel(node, packageName);
  return node;
}

$('#return-to-anchor').addEventListener('click', () => {
  const origin = activeTab?.originPath ? tabs.get(activeTab.originPath) : null;
  if (origin) activateTab(origin);
});

function syncFullscreenControl() {
  const fullscreen = Boolean(document.fullscreenElement);
  const button = $('#fit-view');
  const label = fullscreen ? 'Exit full screen' : 'Enter full screen';
  button.title = label;
  button.setAttribute('aria-label', label);
  button.setAttribute('aria-pressed', String(fullscreen));
  replaceIcon(button, fullscreen ? 'minimize-2' : 'maximize-2');
  globalThis.requestAnimationFrame(() => {
    const canvas = activeTab?.modeler.get('canvas');
    canvas?.resized();
    canvas?.zoom('fit-viewport');
  });
}

$('#fit-view').addEventListener('click', async () => {
  try {
    if (document.fullscreenElement) {
      if (!document.exitFullscreen) throw new Error('Exiting full screen is not supported by this browser');
      await document.exitFullscreen();
    } else {
      const app = $('#app');
      if (!app.requestFullscreen) throw new Error('Full screen is not supported by this browser');
      await app.requestFullscreen();
    }
  } catch (error) { showToast(error.message); syncFullscreenControl(); }
});
document.addEventListener('fullscreenchange', syncFullscreenControl);
document.addEventListener('fullscreenerror', () => showToast('The browser could not change full screen mode'));

function syncMarkdownControl() {
  const button = $('#toggle-markdown');
  const label = editingMarkdown ? 'Read Markdown' : 'Edit Markdown';
  button.title = label;
  button.setAttribute('aria-label', label);
  button.setAttribute('aria-pressed', String(editingMarkdown));
  button.classList.toggle('active', editingMarkdown);
  replaceIcon(button, editingMarkdown ? 'book-open' : 'pencil-line');
}

$('#toggle-markdown').addEventListener('click', async () => {
  try {
    if (editingMarkdown) {
      await flushMarkdown();
      await renderMarkdown($('#markdown-source').value);
      editingMarkdown = false;
    } else {
      editingMarkdown = true;
    }
    $('#markdown-source').classList.toggle('hidden', !editingMarkdown);
    $('#markdown-rendered').classList.toggle('hidden', editingMarkdown);
    syncMarkdownControl();
    if (editingMarkdown) $('#markdown-source').focus();
  } catch (error) { showToast(error.message); }
});
$('#markdown-source').addEventListener('input', scheduleMarkdownSave);

function syncHistoryControls() {
  const stack = activeTab?.modeler.get('commandStack');
  const busy = activeTab?.deletionBusy || activeTab?.deletionUncertain;
  $('#undo-model').disabled = !stack?.canUndo() || busy;
  $('#redo-model').disabled = !stack?.canRedo() || busy;
}
$('#undo-model').addEventListener('click', () => activeTab?.modeler.get('commandStack').undo());
$('#redo-model').addEventListener('click', () => activeTab?.modeler.get('commandStack').redo());
document.addEventListener('keydown', event => {
  if (!activeTab || event.target.closest?.('input,textarea,select,[contenteditable="true"],dialog')) return;
  if (document.querySelector('dialog[open]') || !$('#assistant-modal').classList.contains('hidden')) return;
  const key = event.key.toLowerCase(), modifier = event.metaKey || event.ctrlKey;
  const stack = activeTab.modeler.get('commandStack');
  if (modifier && (key === 'z' || key === 'y')) {
    event.preventDefault(); event.stopImmediatePropagation();
    if (key === 'y' || event.shiftKey) stack.redo(); else stack.undo();
    syncHistoryControls();
  } else if (!modifier && (key === 'delete' || key === 'backspace')) {
    const selection = activeTab.modeler.get('selection').get();
    if (selection.length) { event.preventDefault(); event.stopImmediatePropagation(); activeTab.modeler.get('modeling').removeElements(selection); }
  }
}, true);

async function flushAllDeletionEdits() {
  for (const tab of tabs.values()) await flushDiagram(tab);
  await flushMarkdown();
  await queue.waitForAll();
}

async function reconcileReferenceDeletion(journal, restoring = false) {
  const contents = restoring ? journal.before : journal.after;
  clearTimeout(markdownTimer); markdownTimer = null;
  for (const [path,content] of Object.entries(contents)) {
    if (path === '@discovery') continue;
    if (content === null) queue.setBaseRevision(path, 'missing');
    queue.setBaseContent(path, content || '');
    // Obtain the server's authored revision (Markdown headers are derived metadata).
    if (content !== null) await readFile(path);
    const tab = tabs.get(path);
    if (tab) {
      clearTimeout(tab.diagramTimer); tab.diagramTimer = null;
      if (content === null) await discardTab(tab);
      else if (path !== journal.source || !tab.deletionBusy) await importTabXML(tab, content);
    }
  }
  selectedElement = null;
  await updateInspector();
  showToast(restoring ? 'Removal restored.' : 'References removed. Documentation retained or archived as selected.');
}

$('#reference-library').addEventListener('click', () => openReferenceLibrary({
  api, openDiagram, showError: showToast, beforeRestore: flushAllDeletionEdits,
  restored: journal => reconcileReferenceDeletion(journal, true),
  showPackage: async (source,target) => {
    await flushAllDeletionEdits();
    await api('/api/reference-discovery/show', { method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({source,target}) });
    await openDiagram(source);
    ensureCmmnPackageNode(tabs.get(source), packageNameForCmmnPath(target));
    await flushDiagram(tabs.get(source));
  },
}));

async function initialize() {
  const localRuntime = await api('/api/runtime/health');
  daemon.projectId = localRuntime.projectId;
  daemon.generation = localRuntime.generation;
  document.title = 'Software Schematic';
  try {
    const metadata = await api('/api/project');
    document.title = projectDocumentTitle(metadata?.name);
    assistantProvider = metadata?.assistant_provider || null;
  } catch {}
  assistantCapabilities = await api('/api/assistant/capabilities');
  if (assistantCapabilities.version !== ASSISTANT_SCHEMA_VERSION) throw new Error('Diagram assistant capability version is incompatible');
  if (assistantCapabilities.digest !== DIAGRAM_OPERATION_REGISTRY.digest) throw new Error('Diagram assistant capability manifest does not match the editor');
  const localOperations = Object.keys(DIAGRAM_OPERATION_REGISTRY.operations).sort();
  const remoteOperations = Object.keys(assistantCapabilities.operations || {}).sort();
  if (JSON.stringify(localOperations) !== JSON.stringify(remoteOperations)) throw new Error('Diagram assistant operation registry does not match the editor');
  const diagramPaths = await api('/api/diagrams');
  projectAnchorPath = selectProjectAnchor(diagramPaths);
  await openDiagram(projectAnchorPath);
  const anchor = tabs.get(projectAnchorPath);
  if (anchor.adapter.kind === 'cmmn') {
    const suppressed = await api('/api/reference-discovery');
    for (const path of diagramPaths.filter((path) => path !== projectAnchorPath && path.endsWith('/main.cmmn') && !suppressed.some(([source,target]) => source === projectAnchorPath && target === path))) {
      ensureCmmnPackageNode(anchor, packageNameForCmmnPath(path));
    }
    await flushDiagram(anchor);
  }
  const inbox = await api('/api/assistant/inbox');
  if (inbox.length) offerAssistantReview(() => reviewSubmittedProposal(inbox[0]));
  if (daemon) {
    const proposals = await api(runtimePath('/api/runtime/proposals'));
    const pending = proposals.find((proposal) => proposal.state === 'awaitingReview');
    if (pending) offerAssistantReview(() => reviewRuntimeProposal(pending));
    await pollRuntime();
  }
}

syncMarkdownControl();
initialize().catch((error) => showToast(error.message));
