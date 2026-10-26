// All manual modeler deletion entry points pass through the command stack.
export function removalElements(command, context) {
  const roots = command === 'elements.delete' ? context.elements || [] : command === 'shape.delete' ? [context.shape] : [];
  const found = new Map();
  const visit = element => {
    if (!element || found.has(element.id)) return;
    found.set(element.id, element);
    for (const child of element.children || []) visit(child);
    for (const connection of [...(element.incoming || []), ...(element.outgoing || [])]) found.set(connection.id, connection);
  };
  roots.forEach(visit);
  return [...found.values()];
}
export function isReference(tab, element) {
  if (element.labelTarget || !tab.adapter.isComposable(element)) return false;
  const type = tab.adapter.businessType(element);
  // Unnamed references still need a clear deletion choice; inline subprocesses don't.
  return type !== 'bpmn:SubProcess' || Boolean(tab.adapter.elementName(element));
}
const post = (api, path, value) => api(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(value) });

async function commitRemoval(api, value) {
  try { return await post(api, '/api/reference-deletions/commit', value); }
  catch (error) {
    if (error.status && error.status < 500) throw error;
    // A lost response must retry the same identity, never apply a second removal.
    try { return await post(api, '/api/reference-deletions/commit', value); }
    catch (retryError) { if (!retryError.status || retryError.status >= 500) retryError.uncertain = true; throw retryError; }
  }
}

export function deletionDialog(preview) {
  const dialog = document.createElement('dialog');
  dialog.className = 'reference-dialog';
  dialog.setAttribute('aria-labelledby', 'reference-deletion-title');
  const title = document.createElement('h2'); title.id = 'reference-deletion-title'; title.textContent = 'Remove diagram references?';
  const explanation = document.createElement('p');
  explanation.textContent = 'Remove references only to keep their documentation and diagrams, or archive unused content so you can restore it later. Removed references will stay removed after reload.';
  dialog.append(title, explanation);
  const list = document.createElement('ul');
  for (const target of preview.targets) {
    const item = document.createElement('li');
    item.textContent = `${target.path} — ${target.reason} ${target.archiveable ? `${target.files.length} target files available to archive.` : ''}${target.callers.length ? ` Callers: ${target.callers.map(c => `${c.id} in ${c.source}`).join(', ')}.` : ''}`;
    list.append(item);
  }
  if (!preview.targets.length) { const item = document.createElement('li'); item.textContent = 'No resolved target content will be archived.'; list.append(item); }
  const occurrences = document.createElement('p'); occurrences.textContent = `Occurrences: ${preview.ids.join(', ')} in ${preview.source}`;
  const docs = document.createElement('p'); docs.textContent = preview.localDocuments.length ? `Local documentation: ${preview.localDocuments.join(', ')}` : 'No exclusively owned local documentation to archive.';
  dialog.append(occurrences, list, docs);
  const status = document.createElement('p'); status.setAttribute('role', 'status'); dialog.append(status);
  const footer = document.createElement('footer');
  dialog.append(footer); document.body.append(dialog);
  let resolve, chosen = false;
  const result = new Promise(r => { resolve = r; });
  const choose = value => { if (chosen) return; chosen = true; for (const button of footer.querySelectorAll('button')) button.disabled = true; status.textContent = value === null ? '' : 'Saving removal…'; resolve(value); };
  for (const [label,value] of [['Cancel',null], ['Remove reference only',false], ['Remove reference and archive unused content',true]]) {
    const button = document.createElement('button'); button.type = 'button'; button.className = 'secondary-button'; button.textContent = label; button.onclick = () => choose(value); footer.append(button);
  }
  dialog.addEventListener('cancel', e => { e.preventDefault(); if (!chosen) choose(null); });
  dialog.showModal(); footer.querySelectorAll('button')[1].focus();
  return { result, close: () => { dialog.close(); dialog.remove(); } };
}

export function installReferenceDeletion(tab, { api, flushAll, reconcile, showError, confirm = deletionDialog, manual = () => true, historyChanged = () => {} }) {
  const stack = tab.modeler.get('commandStack');
  const execute = stack.execute.bind(stack), undo = stack.undo.bind(stack), redo = stack.redo.bind(stack);
  const histories = [];
  let bypass = false;
  const guarded = callback => { bypass = true; try { return callback(); } finally { bypass = false; } };
  async function remove(command, context, elements) {
    if (tab.deletionBusy) return;
    tab.deletionBusy = true;
    let dialog, changed = false, committed = false;
    try {
      await flushAll();
      const preview = await post(api, '/api/reference-deletions/preview', { source: tab.path, ids: elements.map(e => e.id) });
      dialog = confirm(preview);
      const archive = await dialog.result;
      if (archive === null) return;
      const beforeIndex = stack._stackIdx;
      guarded(() => execute(command, context)); changed = true;
      // Retain history even if commit fails: the rolled-back command remains on
      // the modeler's redo stack and must still require a fresh confirmation.
      const history = { id: preview.id, beforeIndex, afterIndex: stack._stackIdx, command, context, archive, ids: preview.ids, undoAction: stack._stack[stack._stackIdx], redoAction: stack._stack[beforeIndex + 1] };
      histories.push(history);
      const { xml } = await tab.adapter.saveXML({ format: true });
      const journal = await commitRemoval(api, { id: preview.id, xml, archive });
      committed = true; history.id = journal.id;
      await reconcile(journal);
    } catch (error) {
      if (error.uncertain) { tab.deletionUncertain = true; if (tab.container) tab.container.inert = true; }
      else if (changed && !committed) guarded(undo);
      showError(`Removal could not finish: ${error.message}. Your files and archive are retained; reload before retrying if the save result is uncertain.`);
    } finally { tab.deletionBusy = false; dialog?.close(); historyChanged(); }
  }
  stack.execute = function(command, context) {
    if (bypass || stack._currentExecution?.actions?.length) return execute(command, context);
    if (tab.deletionBusy || tab.deletionUncertain) return;
    const elements = removalElements(command, context);
    if (manual() && elements.some(e => isReference(tab,e))) { void remove(command,context,elements); return; }
    return execute(command,context);
  };
  stack.undo = function() {
    if (bypass) return undo();
    if (tab.deletionBusy || tab.deletionUncertain) return;
    const history = histories.findLast(h => h.afterIndex === stack._stackIdx && h.undoAction === stack._stack[stack._stackIdx]);
    if (!history) return undo();
    tab.deletionBusy = true;
    void (async () => {
      try {
        await flushAll();
        const journal = await post(api,'/api/reference-deletions/restore',{ id: history.id });
        guarded(undo);
        await reconcile(journal, true);
      } catch (e) { showError(`Cannot undo removal: ${e.message}`); }
      finally { tab.deletionBusy = false; historyChanged(); }
    })();
  };
  stack.redo = function() {
    if (bypass) return redo();
    if (tab.deletionBusy || tab.deletionUncertain) return;
    const history = histories.findLast(h => h.beforeIndex === stack._stackIdx && h.redoAction === stack._stack[stack._stackIdx + 1]);
    if (!history) return redo();
    tab.deletionBusy = true;
    void (async () => {
      let dialog, changed = false, committed = false;
      try {
        await flushAll();
        const preview = await post(api,'/api/reference-deletions/preview',{ source:tab.path, ids:history.ids });
        dialog = confirm(preview); const archive = await dialog.result; if (archive === null) return;
        guarded(redo); changed = true;
        const { xml } = await tab.adapter.saveXML({ format:true });
        const journal = await commitRemoval(api,{ id:preview.id,xml,archive });
        committed = true; history.id = journal.id;
        await reconcile(journal);
      } catch (e) { if (e.uncertain) { tab.deletionUncertain = true; if (tab.container) tab.container.inert = true; } else if (changed && !committed) guarded(undo); showError(`Cannot redo removal: ${e.message}. Reload if the save result is uncertain.`); }
      finally { tab.deletionBusy = false; dialog?.close(); historyChanged(); }
    })();
  };
}

export async function openReferenceLibrary({ api, openDiagram, showPackage, restored, beforeRestore, showError }) {
  const dialog = document.createElement('dialog'); dialog.className = 'reference-dialog'; dialog.setAttribute('aria-label','Diagrams and archives');
  const heading = document.createElement('h2'); heading.textContent = 'Diagrams and archives'; dialog.append(heading);
  const close = document.createElement('button'); close.textContent = 'Close'; close.onclick = () => { dialog.close(); dialog.remove(); }; dialog.append(close);
  document.body.append(dialog); dialog.showModal();
  dialog.addEventListener('close', () => dialog.remove());
  const action = (label, run) => { const b = document.createElement('button'); b.textContent = label; b.className = 'secondary-button'; b.onclick = async () => { b.disabled = true; try { await run(); close.click(); } catch (e) { showError(e.message); b.disabled = false; } }; return b; };
  try {
    const paths = await api('/api/diagrams'), suppressions = await api('/api/reference-discovery');
    for (const path of paths) {
      const row = document.createElement('p'); row.append(document.createTextNode(path+' ')); row.append(action('Open diagram',()=>openDiagram(path)));
      for (const [source,target] of suppressions) if (target === path) row.append(action(`Show package link in ${source}`,()=>showPackage(source,target)));
      dialog.append(row);
    }
    const heading = document.createElement('h3'); heading.textContent = 'Recoverable removals'; dialog.append(heading);
    for (const archive of await api('/api/reference-deletions')) {
      if (archive.phase !== 'committed') continue;
      const row = document.createElement('p'); row.append(document.createTextNode(`${archive.source}: ${archive.files.length} archived files `));
      row.append(action('Restore removal',async () => { await beforeRestore(); const journal = await post(api,'/api/reference-deletions/restore',{ id:archive.id }); await restored(journal); })); dialog.append(row);
    }
  } catch (e) { showError(e.message); close.click(); }
}
