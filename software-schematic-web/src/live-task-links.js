// Goal work links to system pools; implementation work links to individual nodes.
export function taskNodeRefs(task) {
  return [...new Set([task.nodeRef, ...(task.systemRefs || [])].filter(Boolean))];
}

export function taskIsExecuting(task, now = Date.now()) {
  return task.state === 'running' && task.attempt?.acknowledged === true
    && !task.attempt.revoked && task.attempt.leaseUntil > now;
}

export function executingNodeRefs(state, now = Date.now()) {
  const refs = new Set();
  for (const session of Object.values(state?.sessions || {})) {
    if (session.paused) continue;
    for (const task of Object.values(session.tasks || {})) {
      if (taskIsExecuting(task, now)) {
        for (const ref of taskNodeRefs(task)) if (state.nodes?.[ref]) refs.add(ref);
      }
    }
  }
  return refs;
}
