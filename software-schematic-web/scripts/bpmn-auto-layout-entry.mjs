import fs from 'node:fs';
import { BpmnModdle } from 'bpmn-moddle';
import { layoutProcess } from 'bpmn-auto-layout';

// Only isolated temporary files are read/written here. Original semantic XML is
// never replaced with the library's serialization, including extension attributes.
async function main() {
  try {
    const [major, minor] = process.versions.node.split('.').map(Number);
    if (major < 22 || (major === 22 && minor < 12)) throw new Error('BPMN layout requires Node.js 22.12 or newer');
    const moddle = new BpmnModdle();
    const { rootElement: definitions } = await moddle.fromXML(fs.readFileSync(process.argv[2], 'utf8'));
    function normalizeScope(process) {
      for (const child of process.flowElements || []) {
        if (child.$instanceOf('bpmn:SubProcess')) normalizeScope(child);
      }
      for (const flow of (process.flowElements || []).filter(element => element.$type === 'bpmn:SequenceFlow')) {
        flow.sourceRef.outgoing ??= [];
        flow.targetRef.incoming ??= [];
        if (!flow.sourceRef.outgoing.includes(flow)) flow.sourceRef.outgoing.push(flow);
        if (!flow.targetRef.incoming.includes(flow)) flow.targetRef.incoming.push(flow);
      }
    }
    for (const process of definitions.rootElements.filter(element => element.$type === 'bpmn:Process')) {
      normalizeScope(process);
    }
    const input = await moddle.toXML(definitions);
    const { xml, warnings } = await layoutProcess(input.xml);
    if (warnings.length) throw new Error(warnings.map(warning => `${warning.code}: ${warning.message}`).join('; '));
    const { rootElement: laidOut } = await moddle.fromXML(xml);
    const elements = laidOut.diagrams.flatMap(diagram => diagram.plane.planeElement);
    const bounds = value => ({ x: value.x, y: value.y, width: value.width, height: value.height });
    fs.writeFileSync(process.argv[3], JSON.stringify({
      engine: 'bpmn-auto-layout@2.0.0-alpha.2',
      shapes: elements.filter(element => element.$type === 'bpmndi:BPMNShape').map(element => ({
        id: element.bpmnElement.id, ...bounds(element.bounds), horizontal: element.isHorizontal,
      })),
      edges: elements.filter(element => element.$type === 'bpmndi:BPMNEdge').map(element => ({
        id: element.bpmnElement.id,
        waypoints: element.waypoint.map(point => ({ x: point.x, y: point.y })),
      })),
      labels: elements.filter(element => element.label?.bounds).map(element => ({
        id: element.bpmnElement.id, ...bounds(element.label.bounds),
      })),
    }));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
main();
