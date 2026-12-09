// Count unique unfinished tasks held up directly or indirectly by each task.
export function blockerImpact(tasks, idOf = (task) => task.id, unfinished = (task) => !['complete', 'cancelled'].includes(task.state)) {
  const dependents = new Map();
  for (const task of tasks.filter(unfinished)) {
    for (const dependency of task.dependsOn || []) {
      if (!dependents.has(dependency)) dependents.set(dependency, new Set());
      dependents.get(dependency).add(idOf(task));
    }
  }
  return (id) => {
    const seen = new Set([id]), pending = [...(dependents.get(id) || [])];
    while (pending.length) {
      const next = pending.pop();
      if (seen.has(next)) continue;
      seen.add(next); pending.push(...(dependents.get(next) || []));
    }
    return seen.size - 1;
  };
}

// Defer movement while answering: even moving the same DOM node can break IME input.
export function questionOrder(container) {
  let desired = [];
  const apply = () => {
    if (container.contains(document.activeElement)) return;
    desired.forEach((node, index) => {
      if (container.children[index] !== node) container.insertBefore(node, container.children[index] || null);
    });
  };
  container.addEventListener('focusout', () => queueMicrotask(apply));
  return (nodes) => { desired = nodes; apply(); };
}
