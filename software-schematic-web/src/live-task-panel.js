import { blockerImpact, questionOrder } from './blocker-impact.js';
import { taskNodeRefs, taskIsExecuting } from './live-task-links.js';
const element = (tag, text, className) => { const node = document.createElement(tag); if (text != null) node.textContent = text; if (className) node.className = className; return node; };
export function taskActivity(task, now = Date.now()) {
  if (task.attempt?.phase === 'awaiting-evaluation') return 'Code finished · evaluating updated design scope';
  if (taskIsExecuting(task, now)) return `${task.attempt.provider} · ${task.attempt.phase} · ${task.attempt.activity}`;
  if (task.state === 'running') return 'Worker disconnected · execution unknown';
  return task.blocker || ({ pending: 'Waiting for available worker', dispatched: 'Dispatched · awaiting acknowledgement', blocked: 'Waiting for answer or correction', complete: 'Complete', cancelled: 'Cancelled' }[task.state] || task.state);
}
export function createLiveTaskPanel(root, { command, navigate }) {
  let state = null, selected = null, key = null, nodeSelection = null;
  const questionForms = new Map();
  const questions = element('section', null, 'plan-questions'); questions.setAttribute('aria-label', 'Design questions');
  const orderQuestions = questionOrder(questions);
  const feedback = element('p', '', 'plan-feedback'); feedback.setAttribute('role', 'status');
  const body = element('div'); root.replaceChildren(feedback, questions, body);
  const act = async (value) => { try { await command(value); } catch (error) { feedback.textContent = error.message; } };
  function render() {
    const nextKey = JSON.stringify([state, selected, nodeSelection]); if (nextKey === key) return; key = nextKey;
    const sessions = Object.values(state?.sessions || {});
    if (!sessions.some((s) => s.id === selected)) selected = (sessions.find((s) => !s.paused && Object.values(s.tasks).some((t) => taskIsExecuting(t))) || sessions.find((s) => s.nativeProcessCount > 0) || sessions[0])?.id || null;
    const selectedNode = nodeSelection ? (Object.values(state?.nodes || {}).find((n) => n.input.diagram === nodeSelection.diagram && n.input.sourceId === nodeSelection.sourceId) || Object.values(state?.nodes || {}).find((n) => n.input.diagram === nodeSelection.diagram && n.input.sourceId === nodeSelection.definitionId)) : null;
    if (selectedNode) {
      const linked = (s, predicate) => Object.values(s.tasks).some((t) => taskNodeRefs(t).includes(selectedNode.input.id) && predicate(t));
      const owner = sessions.find((s) => !s.paused && linked(s, (t) => taskIsExecuting(t)))
        || sessions.find((s) => s.id === selected && linked(s, (t) => !['cancelled', 'complete'].includes(t.state)))
        || sessions.find((s) => linked(s, (t) => !['cancelled', 'complete'].includes(t.state)));
      if (owner) selected = owner.id;
    }
    const session = state?.sessions[selected];
    const impact = blockerImpact(Object.values(session?.tasks || {}));
    const pendingQuestions = Object.values(session?.questions || {}).filter((q) => {
      const task = session.tasks[q.taskId];
      return task && task.generation === q.generation && !['complete', 'cancelled'].includes(task.state) && !q.answer;
    }).sort((a, b) => impact(b.taskId) - impact(a.taskId));
    const pendingKeys = new Set(pendingQuestions.map((q) => `${session.id}:${q.id}`));
    for (const [id, form] of questionForms) if (!pendingKeys.has(id)) { form.remove(); questionForms.delete(id); }
    questions.hidden = !pendingQuestions.length;
    for (const question of pendingQuestions) {
      const id = `${session.id}:${question.id}`;
      if (questionForms.has(id)) continue;
      const form = element('form', null, 'plan-question'); form.append(element('p', question.text), element('p', 'Reply in your design chat, or answer here.'));
      const input = element('textarea'); input.setAttribute('aria-label', `Answer: ${question.text}`);
      const send = element('button', 'Send answer'); send.type = 'submit'; form.append(input, send);
      const remove = element('button', 'Delete question', 'secondary-button'); remove.type = 'button';
      remove.addEventListener('click', () => act({ action: 'deleteQuestion', sessionId: session.id, questionId: question.id })); form.append(remove);
      form.addEventListener('submit', (event) => { event.preventDefault(); if (input.value.trim()) act({ action: 'answer', sessionId: session.id, questionId: question.id, answer: input.value }); });
      questionForms.set(id, form); questions.append(form);
    }
    orderQuestions(pendingQuestions.map((q) => questionForms.get(`${session.id}:${q.id}`)));
    body.replaceChildren();
    const select = element('select'); select.setAttribute('aria-label', 'Design chat');
    for (const s of sessions) { const blocked = Object.values(s.tasks).filter((t) => t.state === 'blocked').length; const option = element('option', `${s.name}${blocked ? ` · ${blocked} blocked` : ''}`); option.value = s.id; option.selected = s.id === selected; select.append(option); }
    select.addEventListener('change', () => { selected = select.value; nodeSelection = null; render(); }); body.append(select);
    if (!session) { body.append(element('p', 'Start a design session in chat or select a scope and press Play. Open nodes are evaluated automatically.')); return; }
    const awaitingDesign = session.goals?.some((g) => g.status === 'active') && !session.scopes?.length && !Object.keys(session.tasks).length;
    if (session.goals?.length) {
      const goals = element('section', null, 'plan-goals');
      goals.setAttribute('aria-label', 'Build goals');
      goals.append(element('h3', 'Build goals'));
      const list = element('ul');
      for (const goal of session.goals.filter((g) => g.status === 'active')) {
        const item = element('li', goal.text); item.dataset.goalId = goal.id; list.append(item);
      }
      if (!list.children.length) goals.append(element('p', 'No active build goals.'));
      goals.append(list);
      const history = session.goals.filter((g) => g.status !== 'active' || g.history?.length);
      if (history.length) {
        const details = element('details'); details.append(element('summary', 'Goal history'));
        const past = element('ul');
        for (const goal of history) {
          past.append(element('li', `${goal.text} — ${goal.status}`));
          for (const text of goal.history || []) past.append(element('li', `Previously: ${text}`));
        }
        details.append(past); goals.append(details);
      }
      body.append(goals);
    } else body.append(element('p', `Goal: ${session.goal}`, 'plan-notice'));
    const records = Object.values(session.questions || {});
    if (records.length) {
      const history = element('details'); history.setAttribute('aria-label', 'Manage questions');
      history.append(element('summary', `Manage questions (${records.length})`));
      history.append(element('p', 'Delete obsolete questions. Task status and published documentation are preserved.'));
      for (const question of records) {
        const row = element('div'); row.append(element('p', question.text));
        const remove = element('button', 'Delete question', 'secondary-button');
        remove.setAttribute('aria-label', `Delete question: ${question.text}`);
        remove.addEventListener('click', () => act({ action: 'deleteQuestion', sessionId: session.id, questionId: question.id }));
        row.append(remove); history.append(row);
      }
      body.append(history);
    }
    const answered = Object.values(session.questions || {}).filter((q) => q.answer);
    if (answered.length) {
      const status = element('section', null, 'plan-answer-publications'); status.setAttribute('aria-label', 'Saved blocker answers');
      const pending = answered.filter((q) => !session.answerPublications?.[q.id]?.documents?.length || session.answerPublications[q.id].error);
      status.append(element('p', `${answered.length - pending.length} answer(s) published to node documentation · ${pending.length} awaiting publication`));
      for (const question of pending) {
        const record = session.answerPublications?.[question.id];
        const details = element('details'); details.append(element('summary', record?.error ? 'Answer saved · documentation update failed' : 'Answer saved · publishing to node documentation'));
        details.append(element('p', question.text), element('p', question.answer));
        if (record?.error) details.append(element('p', record.error));
        status.append(details);
      }
      body.append(status);
    }
    // Keep blockers visible at session level even when a closed or unrelated node is selected.
    const allTasks = Object.values(session.tasks);
    const blockers = allTasks.filter((t) => t.state === 'blocked').sort((a, b) => impact(b.id) - impact(a.id));
    const waiting = allTasks.filter((t) => t.state === 'pending' && (t.dependsOn || []).some((id) => session.tasks[id]?.state !== 'complete'));
    if (blockers.length || waiting.length) {
      const section = element('section', null, 'plan-blockers'); section.setAttribute('aria-label', 'Execution blockers');
      section.append(element('h3', `${blockers.length} blocked · ${waiting.length} waiting on prerequisites`));
      if (!allTasks.some((t) => taskIsExecuting(t)) && !session.nativeProcessCount) section.append(element('p', 'Work is waiting on blockers or prerequisites.'));
      const reanalyze = element('button', 'Reanalyze blocked tasks', 'secondary-button');
      reanalyze.addEventListener('click', () => act({ action: 'reanalyzeBlocked', sessionId: session.id })); section.append(reanalyze);
      const details = element('details'); details.append(element('summary', 'Blocker details'));
      for (const task of blockers) details.append(element('p', `${task.label}: ${task.blocker || 'Waiting for answer or correction'}${impact(task.id) ? ` · holds up ${impact(task.id)} task(s)` : ''}`));
      for (const task of waiting) {
        const dependencies = (task.dependsOn || []).filter((id) => session.tasks[id]?.state !== 'complete').map((id) => {
          const dependency = session.tasks[id]; return dependency ? `${dependency.label} (${dependency.state})` : 'Missing prerequisite';
        });
        details.append(element('p', `${task.label}: waiting for ${dependencies.join(', ')}`));
      }
      section.append(details); body.append(section);
    }
    if (session.launchDiagnostic) body.append(element('p', session.launchDiagnostic, 'plan-notice'));
    if (session.nativeProcessCount) body.append(element('p', `${session.nativeProcessCount} native background agent(s) started`, 'plan-notice'));
    const tasks = Object.values(session.tasks).filter((t) => t.state !== 'cancelled' && (!nodeSelection || selectedNode && (selectedNode.status !== 'closed' || taskIsExecuting(t)) && taskNodeRefs(t).includes(selectedNode.input.id) && t.state !== 'complete'));
    if (nodeSelection) {
      body.append(element('p', `Tasks for ${selectedNode?.input.label || 'selected node'}`, 'plan-current-task'));
      const all = element('button', 'All tasks', 'secondary-button'); all.addEventListener('click', () => { nodeSelection = null; render(); }); body.append(all);
      if (!tasks.length) body.append(element('p', 'No current tasks for this node.', 'plan-notice'));
    }
    const pendingStops = Object.values(session.tasks).flatMap((t) => t.attempts || []).filter((a) => a.revoked && !a.stopAcknowledged && a.acknowledged).length;
    if (pendingStops) body.append(element('p', `${pendingStops} native command(s) awaiting stop acknowledgement`, 'plan-notice'));
    const executing = tasks.filter((t) => taskIsExecuting(t)).length;
    body.append(element('p', session.paused ? 'Paused' : awaitingDesign ? 'Waiting for published design' : `${executing} executing · ${tasks.filter((t) => t.state === 'complete').length}/${tasks.length} complete`, 'plan-count'));
    if (!session.paused && tasks.some((t) => t.state === 'pending') && !Object.keys(state.workers).length) body.append(element('p', 'No execution worker connected. Connect Codex or Dot to start coding.', 'plan-notice'));
    const pause = element('button', session.paused ? 'Resume' : 'Pause', 'secondary-button'); pause.addEventListener('click', () => act({ action: 'execute', sessionId: session.id, running: session.paused, ...(session.executionTaskId ? { taskId: session.executionTaskId } : session.executionScopeRef ? { scopeRef: session.executionScopeRef } : {}) })); body.append(pause);
    const list = element('ol', null, 'plan-tasks');
    for (const task of tasks) {
      const row = element('li', null, `plan-task ${task.state === 'running' ? 'active' : task.state}`);
      row.append(element('span', `${task.purpose === 'evaluate' ? 'Evaluate' : task.purpose === 'goal' ? 'Task' : 'Implement'} — ${task.label}${task.purpose === 'implement' ? ': ' + task.scopeOfChange : ''}`, 'plan-task-label'));
      row.append(element('p', taskActivity(task), 'plan-task-state'));
      if (!['complete', 'cancelled'].includes(task.state)) { const run = element('button', 'Run this task', 'secondary-button'); run.addEventListener('click', () => act({ action: 'execute', sessionId: session.id, running: true, taskId: task.id })); row.append(run); }
      const node = state.nodes[task.nodeRef];
      for (const ref of task.systemRefs || []) { const system = state.nodes[ref]; if (!system) continue; const link = element('a', system.input.label); link.href = '#'; link.addEventListener('click', (event) => { event.preventDefault(); navigate({ diagram: system.input.diagram, sourceId: system.input.sourceId }); }); row.append(link); }
      if (node) { const link = element('a', 'View node'); link.href = '#'; link.addEventListener('click', (event) => { event.preventDefault(); navigate({ diagram: node.input.diagram, sourceId: node.input.sourceId }); }); row.append(link); }
      list.append(row);
    }
    body.append(list);
  }
  return { update(next) { state = next; render(); }, current() { return state?.sessions[selected] || null; }, offline() { feedback.textContent = 'Runtime disconnected · execution unknown'; }, status(text) { feedback.textContent = text; }, selectedNode(diagram, sourceId, definitionId) { nodeSelection = sourceId ? { diagram, sourceId, definitionId } : null; render(); } };
}
