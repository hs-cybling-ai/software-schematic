import { blockerImpact, questionOrder } from './blocker-impact.js';
export function centerPlanTarget(canvas, target) {
  const points = target.waypoints?.length ? target.waypoints : [{ x: target.x, y: target.y }, { x: target.x + target.width, y: target.y + target.height }];
  if (points.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y))) { canvas.zoom('fit-viewport'); return; }
  const x = (Math.min(...points.map((p) => p.x)) + Math.max(...points.map((p) => p.x))) / 2;
  const y = (Math.min(...points.map((p) => p.y)) + Math.max(...points.map((p) => p.y))) / 2;
  const box = canvas.viewbox();
  canvas.viewbox({ x: x - box.width / 2, y: y - box.height / 2, width: box.width, height: box.height });
}

/** Resolve a CMMN definition through its exact rendered occurrence, never by label. */
export function resolvePlanTarget(elements, sourceId) {
  const direct = elements.find((element) => element.id === sourceId);
  if (direct) return direct;
  const occurrences = elements.filter((element) => element.businessObject?.definitionRef?.id === sourceId ||
    (element.businessObject?.$parent?.id === sourceId && element.businessObject?.$parent?.casePlanModel?.id === element.id));
  return occurrences.length === 1 ? occurrences[0] : null;
}

/** Execution status is independent of schematic implementation status. */
export function taskPresentation(plan, task, now = Date.now()) {
  const progress = plan.progress; const execution = progress.execution || {};
  const state = progress.workItemStates[task.workItemId];
  if (state === 'complete') return { state: 'complete', label: '✓ Completed' };
  if (progress.state === 'stale') return { state: 'stale', label: 'Design changed' };
  if (execution.disabledTasks?.includes(task.workItemId)) return { state: 'disabled', label: state === 'active' ? 'Skip requested · awaiting checkpoint' : 'Skipped · incomplete' };
  if (execution.questions?.some((q) => q.workItemId === task.workItemId && q.blocking && !q.answer)) return { state: 'blocked', label: 'Question needs an answer' };
  if (state === 'active') {
    if (execution.pauseRequested) return { state: 'active', label: 'Pause requested · awaiting worker' };
    const last = execution.lastContactEpochMs;
    if (!last || now - last > (plan.heartbeatIntervalMs || 30000) * 2) return { state: 'unknown', label: 'Worker disconnected · progress unknown' };
    return { state: 'active', label: '● Running' };
  }
  if (state === 'waitingPermission') return { state: 'blocked', label: 'Waiting for modification permission' };
  const unmet = task.dependsOn.filter((id) => progress.workItemStates[id] !== 'complete');
  if (unmet.length) return { state: 'blocked', label: `Waiting for ${unmet.length} prerequisite${unmet.length === 1 ? '' : 's'}` };
  if (execution.paused) return { state: 'pending', label: 'Paused' };
  return { state: state || 'pending', label: state === 'failed' ? 'Failed · retry available' : 'Pending' };
}

function el(tag, text, className) {
  const node = document.createElement(tag); if (text != null) node.textContent = text;
  if (className) node.className = className; return node;
}
function button(text, action) {
  const node = el('button', text, 'secondary-button compact'); node.type = 'button'; node.addEventListener('click', action); return node;
}

function link(text, action, href = '#') {
  const a = el('a', text); a.href = href; a.addEventListener('click', (event) => { event.preventDefault(); action(); }); return a;
}
export const buildChat = (plan) => plan?.chat || { id: 'legacy', name: 'Unassigned chat' };
export function buildChats(plans) {
  const chats = new Map();
  for (const plan of plans) {
    const id = buildChat(plan).id, prior = chats.get(id);
    if (!prior || (plan.isCurrent && !prior.isCurrent) || (Boolean(plan.isCurrent) === Boolean(prior.isCurrent) && (plan.updatedAtEpochMs || 0) > (prior.updatedAtEpochMs || 0))) chats.set(id, plan);
  }
  return [...chats.values()].map(buildChat).sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
}
export function activeBuildChoices(plans, now = Date.now()) {
  const priority = (p) => p.activeClaim ? (p.lastContactEpochMs && now - p.lastContactEpochMs <= 60000 ? 0 : 1) : p.paused ? 2 : 3;
  return plans.filter((p) => !p.suspended && !['complete', 'stale'].includes(p.state))
    .sort((a,b) => priority(a)-priority(b) || (b.updatedAtEpochMs || 0)-(a.updatedAtEpochMs || 0));
}
export function selectedBuildPlanId(plans, chatId = null) {
  const live = activeBuildChoices(chatId == null ? plans : plans.filter((p) => buildChat(p).id === chatId));
  const selected = live.filter((p) => p.isCurrent);
  if (selected.length === 1) return selected[0].planId;
  const running = live.filter((p) => p.activeClaim);
  return running.length === 1 ? running[0].planId : live.length === 1 ? live[0].planId : null;
}
const phaseNames = { preparing: 'Preparing tasks', clarifying: 'Clarifying', authoring: 'Authoring', testing: 'Testing', reviewing: 'Reviewing', publishing: 'Publishing', waiting: 'Waiting' };
const opaqueLabel = (label) => !label || /^urn:|^work-[a-f0-9]+$/.test(label) || (!/\s/.test(label) && label.includes('_'));
export function readableTaskName(plan, item) {
  const label = plan.taskLabels?.[item.workItemId] || item.label;
  return opaqueLabel(label) ? 'Clarify the unnamed task' : label;
}
function stepName(plan, step, item) {
  // A worker-authored substep must never hide its authoritative schematic parent.
  if (item) {
    const name = readableTaskName(plan, item);
    if (!step || opaqueLabel(step.label) || step.label.includes(name)) return step && !opaqueLabel(step.label) ? step.label : name;
    const action = /^(verify|test|check)\b/i.test(step.label) ? 'Verify' : /^(clarify|review|publish)\b/i.exec(step.label)?.[0] || 'Implement';
    return `${action} — ${name}`;
  }
  return step && !opaqueLabel(step.label) ? step.label : 'Verify and finalize build';
}
export function buildState(plan, now = Date.now()) {
  if (!plan) return 'No active build';
  const p = plan.progress, e = p.execution || {}, t = e.tracking || {};
  if (p.state === 'complete') return 'Completed';
  if (p.state === 'stale') return 'Design changed · replan required';
  if (plan.suspended) return e.pauseRequested && !e.paused ? 'Suspending · awaiting worker checkpoint' : 'Suspended';
  if (e.paused) return 'Paused';
  if (e.pauseRequested) return 'Pause requested · awaiting worker';
  if (p.activeClaim || t.finalizationToken) {
    if (!e.lastContactEpochMs || now - e.lastContactEpochMs > 60000) return 'Worker disconnected · progress unknown';
    if (t.activeSteps?.length > 1) return `${t.activeSteps.length} tasks executing`;
    const currentActivity = t.stepActivities?.[t.activeStep];
    return phaseNames[currentActivity?.phase || t.phase] || 'Worker connected · activity not reported';
  }
  if (p.state === 'failed') return 'Failed · retry available';
  return e.lastContactEpochMs ? 'Waiting for next task or decision' : 'Ready · worker has not started';
}
export function createBuildPlanPanel(root, { control, navigate, loadEvents }) {
  let initialActivePlan = null;
  let current = null, renderedKey = null, onSelect = () => {}, choices = [], selectedNode = null, viewedChatId = null;
  const expanded = new Set(), drafts = new Map(), history = new Map(), questionForms = new Map();
  const questions = el('section', null, 'plan-questions'); questions.setAttribute('aria-label', 'Design questions');
  const orderQuestions = questionOrder(questions);
  const heading = el('div', null, 'plan-heading'), feedback = el('p', '', 'plan-feedback'), body = el('div');
  feedback.setAttribute('role', 'status'); root.append(heading, feedback, questions, body);
  async function send(action) {
    const plan = current;
    try { feedback.textContent = 'Saving…'; await control(plan, action); feedback.textContent = 'Saved · worker acknowledgment appears below.'; }
    catch (error) { feedback.textContent = error.message; }
  }
  function targetLink(ref, label) {
    return link(label || 'Schematic', async () => {
      const citation = current?.citations?.[ref];
      if (!citation?.sourceId) { feedback.textContent = 'Unresolved schematic link: target no longer exists.'; return; }
      try { await navigate(citation, ref); } catch (e) { feedback.textContent = e.message; }
    }, `#schematic-${encodeURIComponent(ref)}`);
  }
  function disclosure(key, title) {
    const d = el('details'); d.open = expanded.has(key); d.append(el('summary', title));
    d.addEventListener('toggle', () => { if (!d.isConnected) return; if (d.open) expanded.add(key); else expanded.delete(key); }); return d;
  }
  function inputForm(label, key, submitText, submit) {
    const form = el('form'), input = el('textarea'); input.rows = 2; input.maxLength = 4096; input.value = drafts.get(key) || ''; input.setAttribute('aria-label', label);
    input.dataset.draftKey = key;
    input.id = `build-field-${encodeURIComponent(key)}`;
    const visibleLabel = el('label', label === 'Guide task' ? 'Guide this task' : 'Your answer'); visibleLabel.htmlFor = input.id;
    input.addEventListener('input', () => drafts.set(key, input.value));
    const save = el('button', submitText, 'secondary-button compact'); save.type = 'submit'; form.append(visibleLabel, input, save);
    form.addEventListener('submit', (e) => { e.preventDefault(); if (input.value.trim()) submit(input.value); }); return form;
  }
  function select(id, chatId = viewedChatId, review = true) { renderedKey = null; onSelect(id, chatId, review); }
  function render(plan) {
    const focused = root.contains(document.activeElement) ? document.activeElement : null;
    const focusKey = focused?.dataset.draftKey;
    const controlFocus = focused?.dataset.focusKey;
    const cursor = focusKey ? [focused.selectionStart, focused.selectionEnd] : null;
    const oldScroll = root.scrollTop;
    const impact = blockerImpact(plan?.manifest.workItems || [], (item) => item.workItemId, (item) => plan.progress.workItemStates[item.workItemId] !== 'complete');
    const pending = (plan?.progress.execution?.questions || []).filter((q) => !q.answer && !['complete', 'stale'].includes(plan.progress.state)).sort((a, b) => impact(b.workItemId) - impact(a.workItemId));
    const ids = new Set(pending.map((q) => `${plan.manifest.planId}:${q.id}`));
    for (const [id, form] of questionForms) if (!ids.has(id)) { form.remove(); questionForms.delete(id); }
    questions.hidden = !pending.length;
    for (const q of pending) {
      const id = `${plan.manifest.planId}:${q.id}`;
      if (questionForms.has(id)) continue;
      const section = el('section', null, 'plan-question'); section.append(el('strong', 'Design question'), el('p', q.text), el('p', 'Reply in your design chat, or answer here.'));
      section.append(inputForm(`Answer: ${q.text}`, `answer:${id}`, 'Save answer', (answer) => send({ kind: 'answer', questionId: q.id, answer })));
      questionForms.set(id, section); questions.append(section);
    }
    orderQuestions(pending.map((q) => questionForms.get(`${plan.manifest.planId}:${q.id}`)));
    current = plan; heading.replaceChildren(); body.replaceChildren();
    heading.append(el('h2', 'Build queue'));
    const chats = buildChats(choices);
    const chatId = viewedChatId || (plan && buildChat(plan).id) || chats[0]?.id;
    if (chats.length) {
      const label = el('label', 'Chat'); label.htmlFor = 'build-chat-selector';
      const selector = el('select'); selector.id = 'build-chat-selector'; selector.setAttribute('aria-label', 'Build chat');
      selector.dataset.focusKey = 'build-chat-selector';
      for (const chat of chats) {
        const active = choices.find((p) => buildChat(p).id === chat.id && p.isCurrent);
        const state = !active ? 'No active plan' : active.paused ? 'Paused' : active.activeClaim ? (active.lastContactEpochMs && Date.now() - active.lastContactEpochMs <= 60000 ? 'Working' : 'Worker disconnected') : active.state === 'failed' ? 'Failed · retry available' : 'Ready';
        const duplicateName = chats.filter((c) => c.name === chat.name).length > 1;
        const name = duplicateName ? `${chat.name} (${chats.filter((c) => c.name === chat.name).findIndex((c) => c.id === chat.id) + 1})` : chat.name;
        const option = el('option', `${name} · ${state}`); option.value = chat.id; selector.append(option);
      }
      selector.value = chatId;
      selector.addEventListener('change', () => select(selectedBuildPlanId(choices, selector.value), selector.value, false));
      heading.append(label, selector);
    }
    const saved = choices.filter((p) => buildChat(p).id === chatId);
    if (saved.length > 1 || saved.some((p) => p.suspended || ['complete', 'stale'].includes(p.state))) {
      const label = el('label', 'Saved plans'); label.htmlFor = 'build-saved-plan-selector';
      const selector = el('select'); selector.id = 'build-saved-plan-selector'; selector.setAttribute('aria-label', 'Saved plans');
      selector.dataset.focusKey = 'build-saved-plan-selector';
      const current = el('option', 'Active plan'); current.value = ''; selector.append(current);
      for (const p of saved) {
        const option = el('option', `${p.scopeLabel} · v${p.version} · ${p.isCurrent ? 'Active' : p.state === 'complete' ? 'Completed' : p.state === 'stale' ? 'Design changed' : 'Suspended'}`);
        option.value = p.planId; selector.append(option);
      }
      selector.value = plan?.manifest.planId || '';
      selector.addEventListener('change', () => select(selector.value || selectedBuildPlanId(choices, chatId), chatId, Boolean(selector.value)));
      heading.append(label, selector);
    }
    if (!plan) {
      body.append(el('p', chatId ? 'No active plan for this chat. Review a saved plan or start a build.' : 'No saved plans. Start a build to see what the AI is working on.', 'plan-notice'));
      if (controlFocus) [...root.querySelectorAll('[data-focus-key]')].find((n) => n.dataset.focusKey === controlFocus)?.focus({ preventScroll: true });
      return;
    }
    heading.append(el('strong', `${plan.manifest.scopeLabel} · v${plan.manifest.version}`));
    const e = plan.progress.execution || {}, tracking = e.tracking || {}, terminal = ['complete', 'stale'].includes(plan.progress.state);
    const status = el('p', buildState(plan), 'plan-run-state'); status.setAttribute('role', 'status'); heading.append(status);
    const pause = button(plan.suspended || e.paused ? 'Resume' : 'Pause', () => send({ kind: plan.suspended || e.paused ? 'resume' : 'pause' })); pause.disabled = terminal || (e.pauseRequested && !e.paused); const queueSummary = el('div', null, 'plan-summary'); queueSummary.append(pause); body.append(queueSummary);
    if (plan.progress.diagnostic) body.append(el('p', plan.progress.diagnostic, 'plan-notice'));
    const items = plan.manifest.workItems, steps = tracking.steps || [], results = tracking.results || {};
    const activeIds = tracking.activeSteps?.length ? tracking.activeSteps : tracking.activeStep ? [tracking.activeStep] : [];
    // Keep unprepared work visible; never invent a historical step result.
    const rows = items.flatMap((item) => {
      const children = steps.filter((s) => s.workItemId === item.workItemId);
      return children.length ? children.map((step) => ({ item, step })) : [{ item }];
    });
    rows.push(...steps.filter((s) => !s.workItemId).map((step) => ({ step })));
    if (!steps.some((s) => !s.workItemId) && plan.progress.state !== 'complete') rows.push({ finalization: true });
    const done = rows.filter(({ item, step }) => step ? results[step.id]?.state === 'complete' : item && plan.progress.workItemStates[item.workItemId] === 'complete').length;
    queueSummary.prepend(el('p', `${done}/${rows.length} tasks completed`, 'plan-count'));
    const list = el('ol', null, 'plan-tasks');
    for (const { item, step, finalization } of rows) {
      const id = step?.id || item?.workItemId || 'finalization';
      const result = results[id] || {};
      const reported = tracking.stepActivities?.[id];
      const rowPhase = reported?.phase || tracking.phase;
      const rowPhaseStarted = reported?.phaseStartedAtEpochMs || tracking.phaseStartedAtEpochMs;
      const rowActivityReported = reported?.reportedAtEpochMs || tracking.activityUpdatedAtEpochMs;
      const rowActivityText = reported?.text || tracking.activity;
      let presentation = item ? taskPresentation(plan, item) : { state: 'pending', label: 'Waiting for final verification' };
      if (step && result.state === 'complete') presentation = { state: 'complete', label: '✓ Completed' };
      else if (step && result.skipRequested) presentation = { state: 'disabled', label: activeIds.includes(id) ? 'Skip requested · awaiting checkpoint' : 'Skipped · incomplete' };
      else if (step && result.state === 'failed') presentation = { state: 'failed', label: 'Failed · retry available' };
      else if (step && !['blocked', 'disabled', 'stale'].includes(presentation.state) && step.dependsOn?.some((dependency) => results[dependency]?.state !== 'complete')) presentation = { state: 'blocked', label: 'Waiting for prerequisite tasks' };
      else if (step && !activeIds.includes(id) && !['blocked', 'disabled', 'stale'].includes(presentation.state)) presentation = { state: 'pending', label: 'Pending' };
      else if (step && activeIds.includes(id) && !item) presentation = { state: 'active', label: buildState(plan) };
      const row = el('li', null, `plan-task ${presentation.state}`); row.dataset.taskId = id;
      if (selectedNode && item) row.classList.toggle('node-selected', [item.entityRef, ...(item.contextRefs || [])].some((ref) => plan.citations?.[ref]?.diagram === selectedNode.diagram && [selectedNode.id, selectedNode.definitionId].includes(plan.citations?.[ref]?.sourceId)));
      const taskName = stepName(plan, step, item);
      const top = el('div', null, 'plan-task-top');
      const marker = el('span', presentation.state === 'complete' ? '✓' : presentation.state === 'active' ? '●' : '○', 'plan-task-marker');
      marker.setAttribute('aria-label', presentation.state === 'complete' ? 'Completed' : 'Incomplete');
      top.append(marker, el('span', taskName, 'plan-task-label'));
      if (item && !terminal && presentation.state !== 'complete') {
        const skipped = step ? Boolean(result.skipRequested) : Boolean(e.disabledTasks?.includes(item.workItemId));
        const toggle = button(skipped ? 'Off' : 'On', () => send(step ? { kind: 'skipStep', stepId: id, skipped: !skipped } : { kind: 'setEnabled', workItemId: item.workItemId, enabled: skipped }));
        toggle.className = 'plan-task-toggle'; toggle.setAttribute('role', 'switch'); toggle.setAttribute('aria-checked', String(!skipped)); toggle.setAttribute('aria-label', `Enable task: ${taskName}`); toggle.title = skipped ? 'Restore task' : 'Skip task'; top.append(toggle);
      }
      row.append(top);
      if (step && !opaqueLabel(step.label) && step.label !== taskName) row.append(el('p', step.label, 'plan-row-activity'));
      const claimed = item && plan.progress.activeClaim?.workItemId === item.workItemId;
      const active = presentation.state === 'active' || (claimed && (!step || activeIds.includes(id))) || (step && activeIds.includes(id) && !['complete','disabled','stale'].includes(presentation.state));
      const connected = Boolean(e.lastContactEpochMs && Date.now() - e.lastContactEpochMs <= (plan.heartbeatIntervalMs || 30000) * 2);
      const phaseMinutes = rowPhaseStarted ? ` · ${Math.max(0, Math.floor((Date.now() - rowPhaseStarted) / 60000))} min` : '';
      const phaseLabel = connected ? `Stage: ${phaseNames[rowPhase] || 'Not reporting its activity'}${phaseMinutes}` : 'Disconnected · current activity unknown';
      if (active) row.classList.add('active', 'plan-current-task');
      row.append(el('p', active ? `${presentation.state === 'disabled' ? `${presentation.label} · ` : ''}${phaseLabel}` : presentation.label, 'plan-task-state'));
      const checksForProgress = step?.checks || item?.baseline?.checks || [];
      const verified = step ? result.checks || {} : item ? plan.evidence.items[item.workItemId]?.checks || {} : {};
      const passed = checksForProgress.filter((name) => verified[name] === 'passed').length;
      const bar = el('progress'); bar.max = Math.max(1, checksForProgress.length); bar.setAttribute('aria-label', `Verification progress: ${taskName}`);
      if (presentation.state === 'complete') bar.value = bar.max;
      else if (!active || !connected || passed) bar.value = passed;
      bar.setAttribute('aria-valuetext', presentation.state === 'complete' ? 'Completed and verified' : active && !connected ? 'Worker disconnected; showing last verified checks' : active && !passed ? 'In progress; verification not yet recorded' : `${passed} of ${checksForProgress.length} checks verified`);
      row.append(bar);
      if (active) {
        const phases = el('div', null, 'plan-task-phases');
        for (const [phase, label] of [['clarifying','Clarify'],['authoring','Author'],['testing','Test'],['reviewing','Review'],['publishing','Publish']]) {
          const phaseNode = el('span', label); if (connected && rowPhase === phase) { phaseNode.className = 'current'; phaseNode.setAttribute('aria-current','step'); } phases.append(phaseNode);
        }
        row.append(phases);
        if (rowActivityText) row.append(el('p', rowActivityText, 'plan-row-activity'));
        const times = [rowActivityReported ? `Activity reported ${new Date(rowActivityReported).toLocaleTimeString()}` : 'No activity update reported', e.lastContactEpochMs ? `Last contact ${new Date(e.lastContactEpochMs).toLocaleTimeString()}` : 'No worker contact'];
        row.append(el('small', times.join(' · '), 'plan-row-contact'));
      }
      if (item) row.append(targetLink(item.entityRef, 'Schematic'));
      if (finalization) { row.append(el('p', 'Integration verification and required publication', 'plan-notice')); list.append(row); continue; }
      const details = disclosure(`${plan.manifest.planId}:${id}`, 'Details');
      if (step?.writePaths?.length) details.append(el('p', `Write boundaries: ${step.writePaths.join(', ')}`));
      if (step?.readOnly) details.append(el('p', 'Read-only task'));
      details.append(el('small', `Reference: ${step?.id || item?.entityRef || id}`));
      details.append(el('p', step?.outcome || item?.baseline?.behavior || 'The worker will prepare smaller tasks before implementation.'));
      const checks = step?.checks || item?.baseline?.checks || [];
      const checkResults = step ? result.checks || {} : plan.evidence.items[item.workItemId]?.checks || {};
      const checkList = el('ul', null, 'plan-checks'); for (const check of checks) checkList.append(el('li', `${check} · ${checkResults[check] || 'Pending'}`)); details.append(checkList);
      if (item) {
        details.append(el('p', `Developer permission: ${{ automatic: 'New / Modify', ask: 'Open — explicit approval required', block: 'Locked' }[item.modificationPolicy] || 'Open — explicit approval required'}`));
        const group = plan.manifest.taskGroups?.find((g) => g.workItemIds.includes(item.workItemId)); if (group) details.append(targetLink(group.anchorRef, group.label));
        for (const ref of item.contextRefs || []) if (ref !== item.entityRef) details.append(targetLink(ref, plan.entities?.find((n) => n.entityRef === ref)?.label || 'Linked schematic'));
        for (const dependency of item.dependsOn || []) details.append(el('p', `Requires: ${items.find((i) => i.workItemId === dependency)?.label || dependency}`));
      }
      for (const dependency of step?.dependsOn || []) details.append(el('p', `Requires: ${steps.find((s) => s.id === dependency)?.label || dependency}`));
      if (item && !terminal && presentation.state !== 'complete') {
        const skipped = step ? result.skipRequested : e.disabledTasks?.includes(item.workItemId);
        details.append(button(skipped ? 'Restore task' : 'Skip task', () => send(step ? { kind: 'skipStep', stepId: id, skipped: !skipped } : { kind: 'setEnabled', workItemId: item.workItemId, enabled: Boolean(skipped) })));
        if (e.disabledTasks?.includes(item.workItemId) && step) details.append(button('Restore work item', () => send({ kind: 'setEnabled', workItemId: item.workItemId, enabled: true })));
      }
      if (!terminal && presentation.state !== 'complete') details.append(inputForm('Guide task', `guide:${plan.manifest.planId}:${id}`, 'Save guidance', (text) => send({ kind: 'guide', workItemId: item?.workItemId || null, stepId: step?.id || null, text })));
      for (const guidance of tracking.guidance || []) if (guidance.stepId ? guidance.stepId === id : guidance.workItemId === item?.workItemId) details.append(el('p', `${guidance.text} · ${{ pending: 'Awaiting worker', acknowledged: 'Worker acknowledged', rejected: 'Rejected · decision required', replanningRequired: 'Replanning required', superseded: 'Superseded by newer guidance' }[guidance.status] || guidance.status}`));
      if (item && plan.progress.activeClaim?.workItemId === item.workItemId && !terminal) {
        details.append(button('Finish MVP and move on', () => send({ kind: 'finishMvp', workItemId: item.workItemId })));
        if (e.mvpTask === item.workItemId) details.append(el('p', e.acknowledgedRevision === e.controlRevision ? 'MVP handoff acknowledged' : 'MVP handoff requested · awaiting checkpoint'));
      }
      const evidence = item && plan.evidence.items[item.workItemId];
      if (evidence) details.append(el('p', `Changed paths: ${evidence.changedPaths.join(', ') || 'None'}`), el('p', evidence.diagnostic || evidence.physicalEffects.join('; ')));
      if (result.diagnostic) details.append(el('p', result.diagnostic));
      if (step && presentation.state === 'complete' && item && plan.progress.workItemStates[item.workItemId] !== 'complete') details.append(el('p', 'Step verified · parent task awaits baseline/contract verification', 'plan-notice'));
      row.append(details);
      list.append(row);
    }
    body.append(list);
    const trace = disclosure(`${plan.manifest.planId}:timeline`, 'Execution history'), page = history.get(plan.manifest.planId) || { events: [], next: 0, hasMore: true };
    for (const event of page.events) {
      const eventTask = steps.find((s) => s.id === event.stepId) || items.find((i) => i.workItemId === event.workItemId);
      const names = { stepStarted: 'Started task', stepResult: 'Recorded verification', stepsPublished: 'Prepared tasks', guidanceSaved: 'Guidance saved', guidanceAcknowledged: 'Guidance received', stepSkipChanged: 'Skip/restore requested', checkpoint: 'Worker checkpoint', heartbeat: 'Worker contact', activity: 'Activity updated', planCompleted: 'Build completed' };
      const line = el('p', `${new Date(event.atEpochMs).toLocaleTimeString()} · ${names[event.kind] || event.kind}`);
      if (eventTask) line.append(el('span', ' · '), link(eventTask.label, () => {
        const id = eventTask.id || eventTask.workItemId;
        expanded.add(`${plan.manifest.planId}:${id}`); render(current);
        [...root.querySelectorAll('[data-task-id]')].find((row) => row.dataset.taskId === id)?.scrollIntoView?.({ block: 'nearest' });
      }));
      trace.append(line);
    }
    const more = button('Load events', async () => { try { const r = await loadEvents(plan.manifest.planId, page.next); history.set(plan.manifest.planId, { ...r, events: [...page.events, ...r.events] }); render(current); } catch (e) { feedback.textContent = e.message; } }); more.disabled = !page.hasMore && plan.progress.progressRevision <= (page.next || 0); trace.append(more); body.append(trace);
    const focusCounts = new Map();
    for (const node of root.querySelectorAll('a,button,summary,textarea,select')) {
      if (node.tagName === 'SELECT') continue;
      const key = `${node.closest('[data-task-id]')?.dataset.taskId || 'panel'}:${node.tagName}:${node.getAttribute('aria-label') || node.textContent}`;
      const count = focusCounts.get(key) || 0; focusCounts.set(key, count + 1);
      node.dataset.focusKey = `${key}:${count}`;
    }
    if (controlFocus && !focusKey) [...root.querySelectorAll('[data-focus-key]')].find((node) => node.dataset.focusKey === controlFocus)?.focus({ preventScroll: true });
    if (focusKey) { const field = [...root.querySelectorAll('textarea')].find((f) => f.dataset.draftKey === focusKey); if (field) { field.focus({ preventScroll: true }); field.setSelectionRange(...cursor); } }
    root.scrollTop = oldScroll;
    if (initialActivePlan !== plan.manifest.planId) {
      initialActivePlan = plan.manifest.planId;
      list.querySelector('.plan-task.active')?.scrollIntoView?.({ block: 'nearest' });
    }
  }
  return {
    update(plan, plans, selectPlan, chatId = null) {
      choices = plans; onSelect = selectPlan; viewedChatId = chatId;
      const key = JSON.stringify([plan?.manifest.planId, plan?.progress.progressRevision, Math.floor(Date.now() / 30000), choices, viewedChatId]);
      if (key !== renderedKey || root.dataset.offline) { renderedKey = key; delete root.dataset.offline; feedback.textContent = ''; render(plan); }
    },
    selectedNode(diagram, id, definitionId = null) { selectedNode = id ? { diagram, id, definitionId } : null; if (current) render(current); },
    offline() { root.dataset.offline = 'true'; render(current); feedback.textContent = 'Runtime unavailable · cached progress and controls unconfirmed.'; },
    status(message) { feedback.textContent = message; },
  };
}
