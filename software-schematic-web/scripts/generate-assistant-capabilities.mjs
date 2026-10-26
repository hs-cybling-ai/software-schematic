import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const descriptor = require('bpmn-moddle/resources/bpmn/json/bpmn.json');
const here = dirname(fileURLToPath(import.meta.url));
const output = resolve(here, '../src/assistant-capabilities.json');
const byName = new Map(descriptor.types.map((type) => [type.name, type]));

function inherits(name, root, seen = new Set()) {
  if (name === root) return true;
  if (seen.has(name)) return false;
  seen.add(name);
  return (byName.get(name)?.superClass || []).some((parent) => inherits(parent, root, seen));
}

function propertiesFor(name, seen = new Set()) {
  if (seen.has(name)) return [];
  seen.add(name);
  const type = byName.get(name);
  if (!type) return [];
  const inherited = (type.superClass || []).flatMap((parent) => propertiesFor(parent, seen));
  const own = (type.properties || []).map((property) => ({
    name: property.name,
    type: property.type || 'String',
    many: Boolean(property.isMany),
    reference: Boolean(property.isReference),
    attribute: Boolean(property.isAttr),
  }));
  return [...new Map([...inherited, ...own].map((property) => [property.name, property])).values()]
    .filter((property) => !['extensionElements', 'documentation'].includes(property.name));
}

function categoryFor(name) {
  if (inherits(name, 'Event')) return name === 'BoundaryEvent' ? 'attachment' : 'event';
  if (inherits(name, 'Activity')) return 'activity';
  if (inherits(name, 'Gateway')) return 'gateway';
  if (name === 'Participant') return 'participant';
  if (name === 'Lane') return 'lane';
  if (inherits(name, 'DataObject') || ['DataObjectReference', 'DataStoreReference'].includes(name)) return 'data';
  if (inherits(name, 'Artifact')) return 'artifact';
  if (inherits(name, 'ConversationNode')) return 'conversation';
  if (inherits(name, 'ChoreographyActivity')) return 'choreography';
  return 'shape';
}

const shapeRoots = ['FlowNode', 'Participant', 'Lane', 'DataObjectReference', 'DataStoreReference', 'Artifact', 'ConversationNode', 'ChoreographyActivity'];
const connectionRoots = ['SequenceFlow', 'MessageFlow', 'Association', 'DataAssociation', 'ConversationLink', 'ConversationAssociation'];
const concrete = descriptor.types.filter((type) => !type.isAbstract);
const shapes = concrete
  .filter((type) => shapeRoots.some((root) => inherits(type.name, root)))
  .filter((type) => !connectionRoots.some((root) => inherits(type.name, root)))
  .map((type) => ({
    type: `bpmn:${type.name}`,
    category: categoryFor(type.name),
    parent: type.name === 'BoundaryEvent' ? 'activity' : type.name === 'Lane' ? 'participantOrLane' : 'canvasOrContainer',
    properties: propertiesFor(type.name),
    lifecycle: { preview: true, apply: true, undo: true, serialize: true, rollback: true },
  }))
  .sort((a, b) => a.type.localeCompare(b.type));
const connections = concrete
  .filter((type) => connectionRoots.some((root) => inherits(type.name, root)))
  .map((type) => ({
    type: `bpmn:${type.name}`,
    category: 'connection',
    properties: propertiesFor(type.name),
    lifecycle: { preview: true, apply: true, undo: true, serialize: true, rollback: true },
  }))
  .sort((a, b) => a.type.localeCompare(b.type));
const eventDefinitions = concrete
  .filter((type) => inherits(type.name, 'EventDefinition'))
  .map((type) => `bpmn:${type.name}`)
  .sort();

const operationNames = [
  'replace_node_type', 'update_node_label', 'update_node_name', 'set_node_status',
  'set_process_reference', 'create_process', 'open_process', 'rename_process',
  'add_flow_node', 'connect_sequence_flow', 'add_participant', 'connect_message_flow',
  'add_bpmn_element', 'connect_bpmn', 'update_bpmn_properties',
  'move_element', 'remove_element', 'disconnect_flow', 'add_plan_item', 'connect_cmmn',
  'replace_diagram_markdown', 'replace_node_markdown', 'replace_edge_markdown',
];
const operations = Object.fromEntries(operationNames.map((name) => [name, {
  diagrams: name.includes('cmmn') || name === 'add_plan_item' ? ['cmmn']
    : ['create_process', 'open_process', 'rename_process', 'replace_node_type', 'add_flow_node', 'connect_sequence_flow', 'add_participant', 'connect_message_flow', 'add_bpmn_element', 'connect_bpmn', 'update_bpmn_properties'].includes(name) ? ['bpmn'] : ['bpmn', 'cmmn'],
  preview: true,
  apply: true,
  undo: true,
  rollback: true,
}]));

const manifest = {
  version: '3.0',
  standard: 'BPMN 2.0',
  source: { package: 'bpmn-moddle', uri: descriptor.uri, prefix: descriptor.prefix },
  operations,
  bpmn: { shapes, connections, eventDefinitions },
};
const canonical = JSON.stringify(manifest);
manifest.digest = createHash('sha256').update(canonical).digest('hex');
await writeFile(output, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`generated ${output} (${shapes.length} shapes, ${connections.length} connections)`);
