// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { createLiveTaskPanel, taskActivity } from '../src/live-task-panel.js';
function fixture() {
  const attempt = { acknowledged: true, leaseUntil: Date.now() + 60_000, provider: 'codex', phase: 'authoring', activity: 'Writing the requested behavior' };
  return { workers: { w: {} }, nodes: { pool: { input: { label: 'rustFS', diagram: 'storage/main.bpmn', sourceId: 'Pool' } } }, sessions: { chat: { id: 'chat', name: 'Storage', goal: 'Run object storage', paused: false, tasks: {
    a: { id: 'a', purpose: 'goal', nodeRef: null, label: 'Deploy rustFS', scopeOfChange: 'Deploy rustFS', systemRefs: ['pool'], state: 'running', attempt, attempts: [], generation: 1 },
    b: { id: 'b', purpose: 'goal', nodeRef: null, label: 'Configure client', state: 'running', attempt: { ...attempt, provider: 'dot' }, attempts: [], generation: 1 },
  }, questions: {} } } };
}
describe('live task queue', () => {
  it('shows real concurrent workers and goal work without task switches', () => {
    const root = document.createElement('div'), command = vi.fn();
    const panel = createLiveTaskPanel(root, { command, navigate: vi.fn() }); panel.update(fixture());
    expect(root.textContent).toContain('2 executing'); expect(root.textContent).toContain('Run object storage');
    expect(root.textContent).toContain('codex'); expect(root.textContent).toContain('dot'); expect(root.textContent).toContain('Deploy rustFS');
    expect(root.querySelectorAll('[role="switch"], input[type="checkbox"]')).toHaveLength(0);
    root.querySelector('button').click(); expect(command).toHaveBeenCalledWith({ action: 'execute', sessionId: 'chat', running: false });
  });
  it('lists concurrent build and test goals and retains goal history', () => {
    const root = document.createElement('div'), state = fixture();
    state.sessions.chat.goals = [
      { id: 'build', text: 'Finish storage', status: 'active', history: ['Build storage'] },
      { id: 'test', text: 'Execute sponsor tests', status: 'active', history: [] },
      { id: 'old', text: 'Old focus', status: 'replaced', history: [] },
    ];
    createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() }).update(state);
    const goals = root.querySelector('[aria-label="Build goals"]');
    expect(goals.querySelectorAll('[data-goal-id]')).toHaveLength(2);
    expect(goals.textContent).toContain('Execute sponsor tests');
    expect(goals.querySelector('details').textContent).toContain('Previously: Build storage');
    expect(goals.querySelector('details').textContent).toContain('Old focus — replaced');
    expect(root.textContent).toContain('2 executing');
  });

  it('shows goals awaiting design without inventing tasks or execution', () => {
    const root = document.createElement('div'), state = fixture(), command = vi.fn();
    state.sessions.chat.tasks = {};
    state.sessions.chat.scopes = [];
    state.sessions.chat.goals = [{ id: 'runtime', text: 'Build runtime', status: 'active', history: [] }, { id: 'tests', text: 'Execute core tests', status: 'active', history: [] }];
    createLiveTaskPanel(root, { command, navigate: vi.fn() }).update(state);
    expect(root.textContent).toContain('Waiting for published design');
    expect(root.textContent).toContain('Build runtime');
    expect(root.textContent).toContain('Execute core tests');
    expect(root.querySelectorAll('.plan-task')).toHaveLength(0);
    expect(command).not.toHaveBeenCalled();
  });

  it('keeps question drafts across updates and sends answers to the same queue', () => {
    const root = document.createElement('div'), command = vi.fn(); const state = fixture();
    state.sessions.chat.tasks.a.state = 'blocked'; state.sessions.chat.tasks.a.attempt = null;
    state.sessions.chat.questions.q = { id: 'q', taskId: 'a', generation: 1, text: 'Which region?', answer: null };
    const panel = createLiveTaskPanel(root, { command, navigate: vi.fn() }); panel.update(state);
    const input = root.querySelector('textarea'); input.value = 'The agreed region'; input.dispatchEvent(new Event('input'));
    document.body.append(root); input.focus(); input.setSelectionRange(4, 9);
    state.workers.w.lastContact = 1; panel.update(state);
    panel.selectedNode('storage/main.bpmn', 'Pool');
    expect(root.querySelector('textarea')).toBe(input);
    expect(document.activeElement).toBe(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([4, 9]);
    expect(root.querySelector('textarea').value).toBe('The agreed region');
    expect(root.querySelectorAll('[aria-label="Design questions"] textarea')).toHaveLength(1);
    root.querySelector('form').dispatchEvent(new Event('submit', { cancelable: true }));
    expect(command).toHaveBeenCalledWith({ action: 'answer', sessionId: 'chat', questionId: 'q', answer: 'The agreed region' });
    panel.selectedNode(null, null);
    expect(root.textContent).toContain('1 executing');
    state.sessions.chat.questions.q.answer = 'The agreed region'; panel.update(state);
    expect(root.querySelector('textarea')).toBeNull(); root.remove();
  });
  it('puts blockers with more downstream impact first and keeps ties stable', () => {
    const root = document.createElement('div'), state = fixture();
    const tasks = state.sessions.chat.tasks;
    tasks.a.state = tasks.b.state = 'blocked';
    tasks.c = { id: 'c', state: 'pending', dependsOn: ['b'] };
    tasks.d = { id: 'd', state: 'pending', dependsOn: ['c'] };
    state.sessions.chat.questions = {
      low: { id: 'low', taskId: 'a', generation: 1, text: 'Isolated choice?' },
      high: { id: 'high', taskId: 'b', generation: 1, text: 'Shared choice?' },
      tie: { id: 'tie', taskId: 'a', generation: 1, text: 'Another isolated choice?' },
    };
    createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() }).update(state);
    expect([...root.querySelectorAll('textarea')].map((field) => field.getAttribute('aria-label'))).toEqual([
      'Answer: Shared choice?', 'Answer: Isolated choice?', 'Answer: Another isolated choice?',
    ]);
  });
  it('shows blockers and cancelled prerequisites outside the selected node and queues reanalysis', () => {
    const root = document.createElement('div'), state = fixture(), command = vi.fn();
    state.sessions.chat.tasks.a = { ...state.sessions.chat.tasks.a, state: 'blocked', attempt: null, blocker: 'Old disk failure' };
    state.sessions.chat.tasks.b = { ...state.sessions.chat.tasks.b, state: 'cancelled', attempt: null };
    state.sessions.chat.tasks.c = { id: 'c', label: 'Read back', state: 'pending', dependsOn: ['b'], attempts: [] };
    const panel = createLiveTaskPanel(root, { command, navigate: vi.fn() });
    panel.update(state); panel.selectedNode('other.bpmn', 'Unrelated');
    const blockers = root.querySelector('[aria-label="Execution blockers"]');
    expect(blockers.textContent).toContain('1 blocked · 1 waiting on prerequisites');
    expect(blockers.textContent).toContain('Old disk failure');
    expect(blockers.textContent).toContain('Configure client (cancelled)');
    blockers.querySelector('button').click();
    expect(command).toHaveBeenCalledWith({ action: 'reanalyzeBlocked', sessionId: 'chat' });
  });

  it('shows saved answers awaiting publication and distinguishes verified documentation', () => {
    const root = document.createElement('div'), state = fixture();
    state.sessions.chat.questions.q = { id: 'q', taskId: 'a', generation: 1, text: 'Which value?', answer: 'Use the approved value' };
    const panel = createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() }); panel.update(state);
    expect(root.querySelector('textarea')).toBeNull();
    expect(root.querySelector('[aria-label="Saved blocker answers"]').textContent).toContain('1 awaiting publication');
    state.sessions.chat.answerPublications = { q: { documents: [], error: 'Revision conflict' } }; panel.update(state);
    expect(root.textContent).toContain('Answer saved · documentation update failed');
    expect(root.textContent).toContain('Use the approved value');
    state.sessions.chat.answerPublications.q = { documents: [{ path: 'docs/A.md', revision: 'verified' }], error: null }; panel.update(state);
    expect(root.textContent).toContain('1 answer(s) published to node documentation · 0 awaiting publication');
  });

  it('does not confuse dispatched or expired work with execution', () => {
    expect(taskActivity({ state: 'dispatched' })).toContain('awaiting acknowledgement');
    expect(taskActivity({ state: 'running', attempt: { acknowledged: true, leaseUntil: 1 } })).toContain('disconnected');
  });
  it('runs one selected task and preserves that selector when resuming', () => {
    const root = document.createElement('div'), command = vi.fn(), state = fixture();
    state.sessions.chat.tasks.a.state = 'pending'; state.sessions.chat.tasks.a.attempt = null;
    const panel = createLiveTaskPanel(root, { command, navigate: vi.fn() }); panel.update(state);
    [...root.querySelectorAll('button')].find((button) => button.textContent === 'Run this task').click();
    expect(command).toHaveBeenCalledWith({ action: 'execute', sessionId: 'chat', running: true, taskId: 'a' });
    command.mockClear(); state.sessions.chat.paused = true; state.sessions.chat.executionTaskId = 'a'; panel.update(state);
    [...root.querySelectorAll('button')].find((button) => button.textContent === 'Resume').click();
    expect(command).toHaveBeenCalledWith({ action: 'execute', sessionId: 'chat', running: true, taskId: 'a' });
  });
  it('filters the Build tab by selected node and shows no tasks for closed nodes', () => {
    const root = document.createElement('div'), state = fixture();
    state.nodes.green = { status: 'open', input: { id: 'green', label: 'Read value', diagram: 'main.bpmn', sourceId: 'Read' } };
    state.nodes.orange = { status: 'in-progress', input: { id: 'orange', label: 'Write value', diagram: 'main.bpmn', sourceId: 'Write' } };
    state.nodes.white = { status: 'closed', input: { id: 'white', label: 'Satisfied value', diagram: 'main.bpmn', sourceId: 'Done' } };
    state.sessions.chat.tasks.read = { id: 'read', nodeRef: 'green', label: 'Read value', purpose: 'implement', scopeOfChange: 'Read the configured value', state: 'pending', attempts: [], generation: 1 };
    state.sessions.chat.tasks.write = { ...state.sessions.chat.tasks.a, id: 'write', nodeRef: 'orange', label: 'Write value', purpose: 'implement', scopeOfChange: 'Write the requested value' };
    state.sessions.chat.tasks.done = { ...state.sessions.chat.tasks.read, id: 'done', nodeRef: 'white', label: 'Satisfied value', state: 'complete' };
    const panel = createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() }); panel.update(state);
    panel.selectedNode('main.bpmn', 'Read'); expect(root.textContent).toContain('Read the configured value'); expect(root.textContent).not.toContain('Deploy rustFS'); expect(root.textContent).not.toContain('Writing the requested behavior');
    panel.selectedNode('main.bpmn', 'Write'); expect(root.textContent).toContain('1 executing'); expect(root.textContent).toContain('Writing the requested behavior');
    panel.selectedNode('main.bpmn', 'Done'); expect(root.querySelectorAll('.plan-task')).toHaveLength(0); expect(root.textContent).toContain('No current tasks');
  });

  it('shows running goal work when its closed system pool is selected', () => {
    const root = document.createElement('div'), state = fixture();
    state.nodes.pool.status = 'closed'; state.nodes.pool.input.id = 'pool';
    const panel = createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() });
    panel.update(state); panel.selectedNode('storage/main.bpmn', 'Pool');
    expect(root.textContent).toContain('Deploy rustFS');
    expect(root.textContent).toContain('1 executing');
    expect(root.textContent).not.toContain('Configure client');
  });

  it('prefers the executing chat over historical tasks on the same node', () => {
    const root = document.createElement('div'), state = fixture();
    state.nodes.pool.status = 'closed'; state.nodes.pool.input.id = 'pool';
    state.sessions = { old: { id: 'old', name: 'Historical', tasks: { done: { ...state.sessions.chat.tasks.a, state: 'complete' } }, questions: {} }, ...state.sessions };
    const panel = createLiveTaskPanel(root, { command: vi.fn(), navigate: vi.fn() });
    panel.update(state);
    expect(panel.current().id).toBe('chat');
    panel.selectedNode('storage/main.bpmn', 'Pool');
    expect(panel.current().id).toBe('chat');
    expect(root.textContent).toContain('1 executing');
  });

});

it('allows deleting obsolete terminal questions without sending an answer', () => {
  const root = document.createElement('div'), state = fixture(), command = vi.fn();
  state.sessions.chat.tasks.a.state = 'complete';
  state.sessions.chat.questions.old = { id: 'old', taskId: 'a', generation: 1, text: 'Old choice?', answer: null };
  const panel = createLiveTaskPanel(root, { command, navigate: vi.fn() }); panel.update(state);
  expect(root.querySelector('textarea')).toBeNull();
  root.querySelector('[aria-label="Delete question: Old choice?"]').click();
  expect(command).toHaveBeenCalledExactlyOnceWith({ action: 'deleteQuestion', sessionId: 'chat', questionId: 'old' });
  delete state.sessions.chat.questions.old; panel.update(state);
  expect(root.querySelector('[aria-label="Manage questions"]')).toBeNull();
});
