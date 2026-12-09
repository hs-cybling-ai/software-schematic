import { describe, expect, it, vi } from 'vitest';
import { NODE_STATUSES } from '../src/core.js';
import { hydrateNodeStatuses, importTabXML, refreshCompletedTab } from '../src/status-rendering.js';

function statusHarness(kind, initialElements) {
  let elements = initialElements;
  const canvas = { addMarker: vi.fn(), removeMarker: vi.fn() };
  const graphics = new Map();
  const registry = {
    getAll: () => elements,
    getGraphics: (element) => {
      if (!graphics.has(element.id)) graphics.set(element.id, { setAttribute: vi.fn() });
      return graphics.get(element.id);
    },
  };
  const adapter = {
    kind,
    elementLabel: (element) => `${kind}-${element.id}`,
    elementStatus: (element) => element.persistedStatus,
    importXML: vi.fn(async (xml) => {
      elements = xml.elements;
      return { warnings: [] };
    }),
    isStatusEligible: (element) => !element.unsupported,
  };
  return {
    canvas,
    graphics,
    tab: {
      adapter,
      modeler: { get: (service) => service === 'canvas' ? canvas : registry },
      nodeStatuses: new Map([['Stale_1', 'closed']]),
    },
  };
}

describe('diagram status rendering lifecycle', () => {
  for (const kind of ['bpmn', 'cmmn']) {
    it(`hydrates every eligible ${kind.toUpperCase()} element before selection`, () => {
      const elements = [
        { id: 'New_1', persistedStatus: 'open' },
        { id: 'Modify_1', persistedStatus: 'in-progress' },
        { id: 'Locked_1', persistedStatus: 'closed' },
        { id: 'Default_1' },
        { id: 'Invalid_1', persistedStatus: 'pending' },
        { id: 'Unsupported_1', persistedStatus: 'open', unsupported: true },
      ];
      const { canvas, graphics, tab } = statusHarness(kind, elements);

      hydrateNodeStatuses(tab);

      expect(tab.nodeStatuses).toEqual(new Map([
        ['New_1', 'open'],
        ['Modify_1', 'in-progress'],
      ]));
      expect(canvas.removeMarker).toHaveBeenCalledTimes(5 * Object.keys(NODE_STATUSES).length);
      expect(canvas.addMarker.mock.calls.map(([element, marker]) => [element.id, marker])).toEqual([
        ['New_1', 'node-status-open'],
        ['Modify_1', 'node-status-in-progress'],
        ['Locked_1', 'node-status-closed'],
        ['Default_1', 'node-status-closed'],
        ['Invalid_1', 'node-status-closed'],
      ]);
      expect(canvas.addMarker.mock.calls.some(([element]) => element.id === 'Unsupported_1')).toBe(false);
      expect(graphics.get('New_1').setAttribute).toHaveBeenCalledWith(
        'aria-label',
        expect.stringContaining(`${kind}-New_1. Open.`),
      );
      for (const id of ['Default_1', 'Invalid_1']) {
        expect(graphics.get(id).setAttribute).toHaveBeenCalledWith(
          'aria-label', expect.stringContaining('Closed. Do not evaluate'),
        );
      }
      expect(graphics.get('Locked_1').setAttribute).toHaveBeenCalledWith(
        'aria-label',
        expect.stringContaining('Closed. Do not evaluate'),
      );
    });
  }

  it('rebuilds cache, markers, and accessible labels after XML reimport', async () => {
    const { canvas, graphics, tab } = statusHarness('bpmn', [{ id: 'Old_1', persistedStatus: 'open' }]);
    hydrateNodeStatuses(tab);
    canvas.addMarker.mockClear();
    canvas.removeMarker.mockClear();

    const replacement = [
      { id: 'Replacement_1', persistedStatus: 'in-progress' },
      { id: 'Replacement_2' },
    ];
    await importTabXML(tab, { elements: replacement });

    expect(tab.adapter.importXML).toHaveBeenCalledOnce();
    expect(tab.nodeStatuses).toEqual(new Map([['Replacement_1', 'in-progress']]));
    expect(canvas.addMarker.mock.calls.map(([element, marker]) => [element.id, marker])).toEqual([
      ['Replacement_1', 'node-status-in-progress'],
      ['Replacement_2', 'node-status-closed'],
    ]);
    expect(canvas.removeMarker).toHaveBeenCalledTimes(2 * Object.keys(NODE_STATUSES).length);
    expect(graphics.get('Replacement_1').setAttribute).toHaveBeenCalledWith(
      'aria-label',
      expect.stringContaining('bpmn-Replacement_1. In progress.'),
    );
  });
});


describe('completed node refresh', () => {
  it('reloads persisted status while preserving the viewport and selected node', async () => {
    const harness = statusHarness('bpmn', [{ id: 'Gas', persistedStatus: 'open' }]);
    const view = { x: 5, y: 8, scale: 1.5 };
    harness.canvas.viewbox = vi.fn().mockReturnValue(view);
    const selected = { get: () => [{ id: 'Gas' }], select: vi.fn() };
    const registry = harness.tab.modeler.get('elementRegistry');
    registry.get = (id) => registry.getAll().find((element) => element.id === id);
    harness.tab.modeler.get = (service) => service === 'canvas' ? harness.canvas : service === 'selection' ? selected : registry;
    const acceptDocument = vi.fn();
    const result = await refreshCompletedTab(harness.tab, { isDirty: () => false,
      loadDocument: async () => ({ content: { elements: [{ id: 'Gas', persistedStatus: 'in-progress' }] }, contentRevision: 'next' }), acceptDocument });
    expect(result.refreshed).toBe(true);
    expect(harness.tab.nodeStatuses.get('Gas')).toBe('in-progress');
    expect(harness.canvas.viewbox).toHaveBeenLastCalledWith(view);
    expect(selected.select).toHaveBeenCalledWith([{ id: 'Gas', persistedStatus: 'in-progress' }]);
    expect(acceptDocument).toHaveBeenCalledOnce();
  });
  it('protects edits that start while the server document is being fetched', async () => {
    const harness = statusHarness('cmmn', []); let dirty = false;
    const acceptDocument = vi.fn();
    const result = await refreshCompletedTab(harness.tab, { isDirty: () => dirty,
      loadDocument: async () => { dirty = true; return { content: 'remote' }; }, acceptDocument });
    expect(result.refreshed).toBe(false);
    expect(acceptDocument).not.toHaveBeenCalled();
    expect(harness.tab.adapter.importXML).not.toHaveBeenCalled();
  });
});
