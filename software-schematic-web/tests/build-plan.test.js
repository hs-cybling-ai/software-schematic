// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { createBuildPlanPanel, taskPresentation, resolvePlanTarget, centerPlanTarget, activeBuildChoices, selectedBuildPlanId, buildChats, readableTaskName, buildState } from '../src/build-plan.js';
const fixture = () => ({
  manifest: { planId: 'one', scopeLabel: 'Checkout', version: '1.0.0', workItems: [
    { workItemId: 'base', entityRef: 'node', label: 'Base behavior', contextRefs: ['child'], dependsOn: [], baseline: { behavior: 'Ship base response', checks: ['baseline'], exclusions: ['replay'] } },
    { workItemId: 'integration', entityRef: 'child', label: 'Verify integration', contextRefs: [], dependsOn: ['base'] },
  ] },
  progress: { state: 'ready', progressRevision: 1, workItemStates: { base: 'pending', integration: 'pending' }, execution: { disabledTasks: [], questions: [], events: [] } },
  evidence: { items: {} }, citations: { node: { diagram: 'main.bpmn', sourceId: 'Task' }, child: { diagram: 'nested/main.bpmn', sourceId: 'Child' } }, entities: [{ entityRef: 'child', label: 'Nested child' }],
});
describe('plan execution presentation', () => {
  it('distinguishes completed, disabled, dependent, stale and disconnected work', () => {
    const p = fixture(); const [base, integration] = p.manifest.workItems;
    p.progress.execution.disabledTasks = ['base'];
    expect(taskPresentation(p, base).state).toBe('disabled');
    expect(taskPresentation(p, integration).state).toBe('blocked');
    p.progress.workItemStates.base = 'complete';
    expect(taskPresentation(p, base).label).toBe('✓ Completed');
    p.progress.execution.disabledTasks = []; p.progress.workItemStates.base = 'active';
    expect(taskPresentation(p, base).state).toBe('unknown');
    p.progress.execution.lastContactEpochMs = Date.now();
    expect(taskPresentation(p, base).state).toBe('active');
    p.progress.execution.pauseRequested = true;
    expect(taskPresentation(p, base).label).toContain('awaiting worker');
    p.progress.state = 'stale'; expect(taskPresentation(p, base).state).toBe('stale');
  });
  it('shows blocking questions and permission waits', () => {
    const p = fixture(); p.progress.execution.questions = [{ workItemId: 'base', blocking: true, answer: null }];
    expect(taskPresentation(p, p.manifest.workItems[0]).label).toContain('answer');
    p.progress.execution.questions = []; p.progress.workItemStates.base = 'waitingPermission';
    expect(taskPresentation(p, p.manifest.workItems[0]).label).toContain('permission');
  });
});
describe('plan panel controls and navigation', () => {
  function mount() {
    const root = document.createElement('section'); document.body.replaceChildren(root);
    const control = vi.fn().mockResolvedValue({}); const navigate = vi.fn().mockResolvedValue({});
    const loadEvents = vi.fn().mockResolvedValue({ events: [], next: null, hasMore: false });
    const panel = createBuildPlanPanel(root, { control, navigate, loadEvents }); const plan = fixture();
    panel.update(plan, [{ planId: 'one', scopeLabel: 'Checkout', version: '1.0.0' }], vi.fn());
    return { root, control, navigate, panel, plan };
  }
  it('shows graph group anchors and developer permission separately from completion', () => {
    const { root, panel, plan } = mount();
    plan.manifest.taskGroups = [{ anchorRef: 'child', label: 'Local process', workItemIds: ['base'], contextRefs: ['child'] }];
    plan.manifest.workItems[0].modificationPolicy = 'ask';
    plan.progress.workItemStates.base = 'complete'; plan.progress.progressRevision++;
    panel.update(plan, [], vi.fn());
    const row = root.querySelector('[data-task-id="base"]');
    expect(row.textContent).toContain('Local process');
    expect(row.textContent).toContain('Open — explicit approval required');
    expect(row.textContent).toContain('Completed');
    expect(plan.manifest.workItems[0].modificationPolicy).toBe('ask');
  });
  it('counts verified completion without group cards or repeated progress bars', () => {
    const { root, panel, plan } = mount();
    const detail = root.querySelector('[data-task-id="base"] details'); detail.open = true; detail.dispatchEvent(new Event('toggle'));
    plan.progress.workItemStates.base = 'complete';
    plan.evidence.items.base = { checks: { baseline: 'passed' }, physicalEffects: [], changedPaths: [] };
    plan.progress.progressRevision++; panel.update(plan, [], vi.fn());
    expect(root.querySelector('.plan-count').textContent).toBe('1/3 tasks completed');
    expect(root.querySelectorAll('.plan-group').length).toBe(0);
    expect(root.querySelectorAll('.plan-task > progress').length).toBe(3);
    expect(root.querySelector('[data-task-id="base"]').classList.contains('complete')).toBe(true);
    expect(root.querySelector('[data-task-id="integration"]').classList.contains('complete')).toBe(false);
    expect(root.querySelector('[data-task-id="base"] details').open).toBe(true);
  });
  it('uses a scheduling switch whose enabled state is separate from completion', async () => {
    const { root,control,navigate }=mount();const toggle=root.querySelector('[role="switch"]');
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(root.querySelector('[data-task-id="base"]').classList.contains('complete')).toBe(false);
    toggle.click();await Promise.resolve();
    expect(control.mock.calls[0][1]).toEqual({kind:'setEnabled',workItemId:'base',enabled:false});
    expect(toggle.getAttribute('aria-checked')).toBe('true');expect(navigate).not.toHaveBeenCalled();
  });
  it('uses schematic text links for exact nested citations and handles missing targets', async () => {
    const { root, navigate, panel, plan } = mount();
    [...root.querySelectorAll('a')].find((a) => a.textContent === 'Nested child').click();
    expect(navigate).toHaveBeenCalledWith(plan.citations.child, 'child');
    delete plan.citations.node; plan.progress.progressRevision++; panel.update(plan, [], vi.fn());
    root.querySelector('[data-task-id="base"] > a').click();
    expect(root.textContent).toContain('Unresolved schematic link');
    expect(root.querySelector('[data-task-id="base"] .plan-task-label').tagName).toBe('SPAN');
  });
  it('renders granular progress, current activity, skipped steps and finalization', () => {
    const { root, panel, plan } = mount();
    plan.progress.activeClaim = { workItemId: 'base', claimedAtEpochMs: Date.now() - 60000 };
    plan.progress.workItemStates.base = 'active';
    plan.progress.execution.lastContactEpochMs = Date.now();
    plan.progress.execution.tracking = {
      steps: [{ id: 's1', workItemId: 'base', label: 'Add request validation', checks: ['valid'], dependsOn: [] }, { id: 's2', workItemId: 'base', label: 'Verify rejected requests', checks: ['invalid'], dependsOn: ['s1'] }],
      results: { s1: { state: 'complete', checks: { valid: 'passed' } }, s2: { state: 'active', skipRequested: true } }, activeStep: 's2', activity: 'Running request validation tests', stepStartedAtEpochMs: Date.now(),
    };
    plan.progress.progressRevision++; panel.update(plan, [], vi.fn());
    expect(root.textContent).toContain('Running request validation tests');
    expect(root.textContent).toContain('Skip requested · awaiting checkpoint');
    expect(root.querySelector('[data-task-id="s1"]').classList.contains('complete')).toBe(true);
    expect(root.querySelector('[data-task-id="s2"]').classList.contains('complete')).toBe(false);
    expect(root.querySelector('[data-task-id="finalization"]').classList.contains('complete')).toBe(false);
  });
  it.each(['clarifying','authoring','testing','reviewing','publishing'])('shows the exact processed task and %s phase from the worker', (phase) => {
    const {root,panel,plan}=mount();
    plan.manifest.workItems[0].label='Sui_P2';
    plan.taskLabels={base:'Connect repayment to settlement finalization'};
    plan.progress.activeClaim={workItemId:'base'};
    plan.progress.workItemStates.base='active';
    plan.progress.execution.lastContactEpochMs=Date.now();
    plan.progress.execution.tracking={phase,activity:'Checking settlement outcomes',activityUpdatedAtEpochMs:Date.now()};
    plan.progress.progressRevision++;panel.update(plan,[],vi.fn());
    expect(root.querySelector('.plan-current-task').textContent).toContain('Connect repayment to settlement finalization');
    expect(root.querySelector('.plan-current-task').textContent.toLowerCase()).toContain(`stage: ${phase}`);
    expect(root.querySelector('.plan-task-label').textContent).not.toContain('Sui_P2');
    expect(root.querySelector('.plan-current-task').textContent).toContain('Activity reported');
  });
  it('renders simultaneous task bars with each task’s own phase and activity', () => {
    const {root,panel,plan}=mount();plan.progress.activeClaim={workItemId:'base'};plan.progress.workItemStates.base='active';plan.progress.execution.lastContactEpochMs=Date.now();
    plan.progress.execution.tracking={activeStep:'write',activeSteps:['test','write'],steps:[{id:'test',workItemId:'base',label:'Verify repayment rollback',checks:['rollback'],dependsOn:[]},{id:'write',workItemId:'base',label:'Add repayment validation',checks:['validation'],dependsOn:[]}],results:{test:{state:'active'},write:{state:'active'}},stepActivities:{test:{phase:'testing',text:'Running rollback tests',reportedAtEpochMs:Date.now()},write:{phase:'authoring',text:'Adding repayment validation',reportedAtEpochMs:Date.now()}}};
    plan.progress.progressRevision++;panel.update(plan,[],vi.fn());
    expect(root.querySelectorAll('.plan-task.active')).toHaveLength(2);
    expect(root.querySelector('[data-task-id="test"]').textContent).toContain('Stage: Testing');
    expect(root.querySelector('[data-task-id="write"]').textContent).toContain('Stage: Authoring');
    expect(root.querySelector('[data-task-id="test"] progress').hasAttribute('value')).toBe(false);
    expect(root.querySelector('[data-task-id="write"] progress').hasAttribute('value')).toBe(false);
    expect(root.querySelector('.plan-run-state').textContent).toBe('2 tasks executing');
  });
  it('reports missing activity without inventing a phase or readable task meaning', () => {
    const {root,panel,plan}=mount();plan.manifest.workItems[0].label='Sui_P2';
    plan.progress.activeClaim={workItemId:'base'};plan.progress.execution.lastContactEpochMs=Date.now();plan.progress.progressRevision++;
    panel.update(plan,[],vi.fn());
    expect(root.querySelector('.plan-current-task').textContent).toContain('Not reporting its activity');
    expect(readableTaskName(plan,plan.manifest.workItems[0])).toBe('Clarify the unnamed task');
  });
  it('explains when a skipped step blocks its dependent', () => {
    const { root, panel, plan } = mount();
    plan.progress.execution.tracking = {
      steps: [{ id: 'first', workItemId: 'base', label: 'Add validation', checks: ['valid'], dependsOn: [] }, { id: 'next', workItemId: 'base', label: 'Verify handler', checks: ['api'], dependsOn: ['first'] }],
      results: { first: { state: 'skipped', skipRequested: true } },
    };
    plan.progress.progressRevision++; panel.update(plan, [], vi.fn());
    expect(root.querySelector('[data-task-id="first"]').textContent).toContain('Skipped · incomplete');
    expect(root.querySelector('[data-task-id="next"]').textContent).toContain('Waiting for prerequisite tasks');
  });
  it('saves guidance without treating it as worker acknowledgment and preserves drafts', async () => {
    const { root, control, panel, plan } = mount();
    const field = root.querySelector('textarea[aria-label="Guide task"]'); field.value = 'Use the existing handler'; field.dispatchEvent(new Event('input')); field.focus(); field.setSelectionRange(2, 5);
    plan.progress.progressRevision++; panel.update(structuredClone(plan), [], vi.fn());
    expect(document.activeElement.value).toBe('Use the existing handler'); expect(document.activeElement.selectionStart).toBe(2);
    document.activeElement.closest('form').dispatchEvent(new Event('submit', { cancelable: true })); await Promise.resolve();
    expect(control.mock.calls[0][1]).toEqual({ kind: 'guide', workItemId: 'base', stepId: null, text: 'Use the existing handler' });
    plan.progress.execution.tracking = { guidance: [{ workItemId: 'base', text: 'Use the existing handler', status: 'pending' }] }; plan.progress.progressRevision++; panel.update(plan, [], vi.fn());
    expect(root.textContent).toContain('Awaiting worker');
  });
  it('switches named chats as a read-only view and reviews saved plans in that chat', () => {
    const { root, panel, plan, control } = mount(); const select = vi.fn();
    plan.chat = {id:'sdk-chat',name:'SDK integration'};
    const plans = [
      {planId:'old',chat:plan.chat,scopeLabel:'SDK baseline',version:'1.0.0',state:'ready',suspended:true},
      {planId:'one',chat:plan.chat,scopeLabel:'SDK',version:'1.1.0',state:'ready',isCurrent:true},
      {planId:'two',chat:{id:'memory-chat',name:'Memory service'},scopeLabel:'Memory',version:'1.0.0',state:'building',isCurrent:true,activeClaim:{}},
    ];
    panel.update(plan, plans, select, 'sdk-chat');
    const chat = root.querySelector('[aria-label="Build chat"]');
    expect(chat.textContent).toContain('SDK integration'); expect(chat.textContent).toContain('Memory service');
    chat.value = 'memory-chat'; chat.dispatchEvent(new Event('change'));
    expect(select).toHaveBeenCalledWith('two','memory-chat',false);
    expect(control).not.toHaveBeenCalled();
    const saved = root.querySelector('[aria-label="Saved plans"]');
    expect(saved.textContent).toContain('SDK baseline'); expect(saved.textContent).not.toContain('Memory');
    saved.value = 'old'; saved.dispatchEvent(new Event('change'));
    expect(select).toHaveBeenCalledWith('old','sdk-chat',true);
    expect(control).not.toHaveBeenCalled();
  });
  it('keeps a chat with no active plan selectable and offers its saved evidence', () => {
    const { root, panel } = mount(); const select = vi.fn();
    panel.update(null, [{planId:'old',chat:{id:'sdk',name:'SDK'},scopeLabel:'SDK',version:'1.0.0',state:'complete',suspended:true}],select,'sdk');
    expect(root.textContent).toContain('No active plan for this chat');
    expect(root.querySelector('[aria-label="Saved plans"]').textContent).toContain('Completed');
  });
  it('resumes a saved plan only through the explicit Resume control', () => {
    const { root, panel, plan, control } = mount(); plan.suspended=true; plan.progress.execution.paused=true;
    panel.update(plan, [], vi.fn());
    expect(root.textContent).toContain('Suspended');
    [...root.querySelectorAll('button')].find((b)=>b.textContent==='Resume').click();
    expect(control).toHaveBeenCalledWith(plan,{kind:'resume'});
  });
  it('preserves keyboard focus on task controls across progress updates', () => {
    const { root, panel, plan } = mount();
    const row = root.querySelector('[data-task-id="base"]');
    const details = row.querySelector('details'); details.open = true; details.dispatchEvent(new Event('toggle'));
    const skip = [...row.querySelectorAll('button')].find((b) => b.textContent === 'Skip task'); skip.focus();
    plan.progress.progressRevision++; panel.update(structuredClone(plan), [], vi.fn());
    expect(document.activeElement.textContent).toBe('Skip task');
    expect(document.activeElement.closest('[data-task-id]').dataset.taskId).toBe('base');
  });
  it('preserves an answer draft and focus during runtime polls, and does not render question HTML', () => {
    const { root, panel, plan } = mount();
    plan.progress.progressRevision++; plan.progress.execution.questions = [{ id: 'q', workItemId: 'base', entityRefs: ['child'], text: '<img src=x onerror=alert(1)>', blocking: true }];
    panel.update(plan, [], vi.fn()); const answer = root.querySelector('textarea'); answer.value = 'Use modeled behavior'; answer.dispatchEvent(new Event('input')); answer.focus();
    answer.setSelectionRange(2, 6);
    plan.progress.progressRevision++;
    panel.update(structuredClone(plan), [], vi.fn());
    panel.selectedNode('main.bpmn', 'Another');
    expect(root.querySelector('[aria-label="Design questions"] textarea')).toBe(answer);
    expect([answer.selectionStart, answer.selectionEnd]).toEqual([2, 6]);
    expect(document.activeElement).toBe(answer); expect(answer.value).toBe('Use modeled behavior'); expect(root.querySelector('img')).toBeNull();
  });
});

it('resolves exact CMMN definition occurrences without guessing between shared instances', () => {
  const instance = { id: 'PlanItem', businessObject: { definitionRef: { id: 'Definition' } } };
  expect(resolvePlanTarget([instance], 'Definition')).toBe(instance);
  expect(resolvePlanTarget([instance], 'PlanItem')).toBe(instance);
  expect(resolvePlanTarget([instance, { id: 'Other', businessObject: instance.businessObject }], 'Definition')).toBeNull();
});

it('centers targets through the shared canvas viewbox API used by BPMN and CMMN', () => {
  const viewbox = vi.fn().mockReturnValue({ x: 0, y: 0, width: 500, height: 300 });
  centerPlanTarget({ viewbox }, { x: 1000, y: 500, width: 100, height: 60 });
  expect(viewbox).toHaveBeenLastCalledWith({ x: 800, y: 380, width: 500, height: 300 });
});

describe('active build selection', () => {
  it('uses the active chat name over a historical title without merging duplicate names', () => {
    const active = {planId:'new',chat:{id:'sdk',name:'SDK integration'},isCurrent:true,updatedAtEpochMs:2};
    const old = {planId:'old',chat:{id:'sdk',name:'Old chat title'},suspended:true,updatedAtEpochMs:3};
    const other = {planId:'other',chat:{id:'other',name:'SDK integration'},isCurrent:true};
    expect(buildChats([active,old,other])).toEqual([other.chat,active.chat]);
  });

  it('prioritizes live workers while retaining ready plans for separate roots', () => {
    const live = { planId: 'live', state: 'building', activeClaim: {}, lastContactEpochMs: 100000 };
    const old = { planId: 'old', state: 'complete' }, ready = { planId: 'new', state: 'ready' };
    expect(activeBuildChoices([old, ready, live], 100001)).toEqual([live, ready]);
    expect(activeBuildChoices([live, { ...live, planId: 'other' }], 100001)).toHaveLength(2);
    expect(activeBuildChoices([ready], 100001)).toEqual([ready]);
    expect(activeBuildChoices([{ ...live, lastContactEpochMs: 1 }], 100001)).toHaveLength(1);
  });
  it('keeps separate chat plans even for the same scope and never revives suspended plans', () => {
    const old = {planId:'old',chat:{id:'sdk',name:'SDK'},scopeRef:'one',version:'1.0.0',state:'ready',suspended:true};
    const newer = {planId:'new',chat:old.chat,scopeRef:'one',version:'1.10.0',state:'ready',isCurrent:true};
    const other = {...newer,planId:'other',chat:{id:'memory',name:'Memory'}};
    expect(activeBuildChoices([old,newer,other])).toEqual([newer,other]);
    expect(activeBuildChoices([old,{...newer,state:'complete'}])).toEqual([]);
    expect(selectedBuildPlanId([old,newer,other], 'sdk')).toBe('new');
    expect(selectedBuildPlanId([old,newer,other], 'memory')).toBe('other');
    expect(selectedBuildPlanId([old,{...newer,state:'complete'},other], 'sdk')).toBe(null);
    expect(selectedBuildPlanId([newer,other])).toBe(null);
  });
  it('follows the shared graph selection instead of a different locally viewed plan', () => {
    const viewed={planId:'two',scopeRef:'b',version:'1.0.0',state:'ready'};
    const executing={planId:'one',scopeRef:'a',version:'1.0.0',state:'building',activeClaim:{},isCurrent:true};
    expect(selectedBuildPlanId([viewed,executing])).toBe('one');
    expect(selectedBuildPlanId([{...viewed,isCurrent:true},{...executing,isCurrent:false,activeClaim:null}])).toBe('two');
  });
  it('labels disconnected and paused work without manufacturing running status', () => {
    const p = fixture(); p.progress.activeClaim = {}; expect(buildState(p)).toContain('disconnected');
    p.progress.execution.paused = true; expect(buildState(p)).toBe('Paused');
  });
});


describe('schematic-grounded queue names', () => {
  it('keeps the authored node visible when a worker invents an unrelated title', () => {
    const root = document.createElement('section');
    const p = fixture();
    p.taskLabels = { base: 'Get Gas Object' };
    p.progress.execution.tracking = { steps: [{ id: 'gas-check', workItemId: 'base', label: 'Verify finalized birth debt evidence handling', checks: [], dependsOn: [] }], results: {} };
    const panel = createBuildPlanPanel(root, { control: vi.fn(), navigate: vi.fn(), loadEvents: vi.fn() });
    panel.update(p, [], vi.fn());
    expect(root.querySelector('.plan-task-label').textContent).toBe('Verify — Get Gas Object');
    expect(root.querySelector('.plan-row-activity').textContent).toBe('Verify finalized birth debt evidence handling');
  });
});
