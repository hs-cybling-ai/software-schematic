// Axum extraction errors are text/plain; application errors are JSON.
export async function httpError(response) {
  const body = await response.text();
  let detail = null;
  try { detail = JSON.parse(body); } catch {}
  const message = (typeof detail?.error === 'string' && detail.error)
    || body.trim() || `${response.status} ${response.statusText}`;
  const error = new Error(message);
  if (detail && typeof detail === 'object') Object.assign(error, detail);
  error.status = response.status;
  return error;
}
