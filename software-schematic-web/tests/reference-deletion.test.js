import { describe, expect, it, vi } from 'vitest';
import { installReferenceDeletion, removalElements, isReference } from '../src/reference-deletion.js';

function fixture(choice = false, failure = false) {
  const element = { id:'Call_A', type:'bpmn:CallActivity', children:[] };
  const stack = { _stack:[], _stackIdx:-1, execute:vi.fn(function(command,context) { this._stack.splice(++this._stackIdx); this._stack.push({command,context}); }), undo:vi.fn(function() { this._stackIdx--; }), redo:vi.fn(function() { this._stackIdx++; }) };
  const tab = { path:'sales/Parent/main.bpmn', modeler:{get:()=>stack}, adapter:{isComposable: e=>e?.type?.includes('CallActivity') || e?.type === 'bpmn:SubProcess',businessType:e=>e.type, elementName:e=>e.name || '', saveXML:vi.fn(async()=>({xml:'after'}))} };
  let count = 0;
  const preview = {id:'deletion-1',source:tab.path, ids:[element.id],targets:[],localDocuments:[]};
  const api = vi.fn(async (path,options) => {
    const input = JSON.parse(options.body);
    if (path.endsWith('/preview')) return {...preview,id:`deletion-${++count}`};
    if (path.endsWith('/restore')) return {id:input.id,phase:'restored'};
    if (failure) { const error = new Error('Revision conflict'); error.status = 409; throw error; }
    return {id:input.id,phase:'committed'};
  });
  const showError = vi.fn(), reconcile = vi.fn(), close = vi.fn();
  const flushAll = vi.fn(async()=>{}), confirm = vi.fn(()=>({result:Promise.resolve(choice),close}));
  const undo = stack.undo, redo = stack.redo, execute = stack.execute;
  installReferenceDeletion(tab,{api,flushAll,reconcile,showError,confirm});
  return {tab,stack,api,showError,reconcile,close,confirm,execute,undo,redo,element};
}
async function settled(tab) { await vi.waitFor(()=>expect(tab.deletionBusy).toBe(false)); }

describe('reference deletion command coordination',()=>{
  it('collects references removed through a selected container and deduplicates connections',()=>{
    const edge={id:'Flow'}; const child={id:'Call',incoming:[edge],outgoing:[edge]};
    expect(removalElements('elements.delete',{elements:[{id:'Container',children:[child]},child]}).map(e=>e.id)).toEqual(['Container','Call','Flow']);
  });
  it('does not treat an unnamed inline subprocess as an external reference',()=>{
    const {tab}=fixture(); expect(isReference(tab,{type:'bpmn:SubProcess'})).toBe(false);
    expect(isReference(tab,{type:'bpmn:SubProcess',name:'sales.Order'})).toBe(true);
  });
  it('cancels before executing or persisting any removal',async()=>{
    const f=fixture(null); f.stack.execute('shape.delete',{shape:f.element}); await settled(f.tab);
    expect(f.execute).not.toHaveBeenCalled(); expect(f.api).toHaveBeenCalledTimes(1); expect(f.close).toHaveBeenCalled();
  });
  it('one grouped deletion gets one prompt and is locked against a second click',async()=>{
    const f=fixture(true); const context={elements:[f.element]};
    f.stack.execute('elements.delete',context); f.stack.execute('elements.delete',context); await settled(f.tab);
    expect(f.confirm).toHaveBeenCalledTimes(1); expect(f.execute).toHaveBeenCalledTimes(1);
    const request=JSON.parse(f.api.mock.calls[1][1].body); expect(request.archive).toBe(true); expect(f.reconcile).toHaveBeenCalled();
  });
  it('rolls the model back if the server refuses a stale commit',async()=>{
    const f=fixture(true,true); f.stack.execute('shape.delete',{shape:f.element}); await settled(f.tab);
    expect(f.undo).toHaveBeenCalledTimes(1); expect(f.stack._stackIdx).toBe(-1); expect(f.showError).toHaveBeenCalled();
  });
  it('coordinates undo with restore, then prompts and rechecks on redo',async()=>{
    const f=fixture(); f.stack.execute('shape.delete',{shape:f.element}); await settled(f.tab);
    f.stack.undo(); await settled(f.tab); expect(f.api.mock.calls.some(([p])=>p.endsWith('/restore'))).toBe(true);
    f.stack.redo(); await settled(f.tab); expect(f.confirm).toHaveBeenCalledTimes(2); expect(f.redo).toHaveBeenCalledTimes(1);
    expect(JSON.parse(f.api.mock.calls.at(-1)[1].body).id).toBe('deletion-2');
  });
  it('allows ordinary edits without prompting and bypasses nested command deletion',()=>{
    const f=fixture(); f.stack.execute('shape.move',{shape:f.element}); expect(f.execute).toHaveBeenCalledTimes(1); expect(f.confirm).not.toHaveBeenCalled();
    f.stack._currentExecution={actions:[{}]}; f.stack.execute('shape.delete',{shape:f.element}); expect(f.execute).toHaveBeenCalledTimes(2);
  });
});

it('retries an uncertain commit with the same identity without deleting twice',async()=>{
  const f=fixture(); const original=f.api.getMockImplementation(); let lost=false;
  f.api.mockImplementation(async(path,options)=>{
    const response=await original(path,options);
    if(path.endsWith('/commit') && !lost) { lost=true; throw new Error('Response lost'); }
    return response;
  });
  f.stack.execute('shape.delete',{shape:f.element}); await settled(f.tab);
  const commits=f.api.mock.calls.filter(([p])=>p.endsWith('/commit')).map(([,o])=>JSON.parse(o.body).id);
  expect(commits).toEqual(['deletion-1','deletion-1']); expect(f.execute).toHaveBeenCalledTimes(1); expect(f.undo).not.toHaveBeenCalled();
});

it('requires confirmation when redoing a removal whose first commit was rejected',async()=>{
  const f=fixture(true,true);
  f.stack.execute('shape.delete',{shape:f.element}); await settled(f.tab);
  f.stack.redo(); await settled(f.tab);
  expect(f.confirm).toHaveBeenCalledTimes(2);
  expect(f.api.mock.calls.filter(([p])=>p.endsWith('/preview'))).toHaveLength(2);
  expect(f.stack._stackIdx).toBe(-1);
});
