// Drives the app's surfaces through the browser engine's debugging port (development builds only).
//   node drive.mjs <port> <surface> <expression | @file.js> [--shot <png>]
// The expression runs inside the page as the body of an async function; its return value is printed as JSON.
import { readFileSync, writeFileSync } from 'node:fs';

const [port, surface, source, ...rest] = process.argv.slice(2);
const shot = rest[0] === '--shot' ? rest[1] : null;
const body = source?.startsWith('@') ? readFileSync(source.slice(1), 'utf8') : (source ?? 'return null');

const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = pages.find((p) => p.type === 'page' && p.url.includes(`surface=${surface}`));
if (!page) {
  console.error('no page for', surface, 'among', pages.map((p) => p.url));
  process.exit(2);
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = () => fail(new Error('cannot connect')); });
let next = 1;
const waiting = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); }
};
const call = (method, params = {}, limit = 60000) => new Promise((ok) => {
  const id = next++;
  waiting.set(id, ok);
  // A hidden page never answers some requests (a screenshot, for one): give up instead of hanging.
  setTimeout(() => { if (waiting.delete(id)) ok({ error: { message: `${method} timed out` } }); }, limit).unref();
  ws.send(JSON.stringify({ id, method, params }));
});

const result = await call('Runtime.evaluate', {
  expression: `(async () => { ${body} })()`,
  awaitPromise: true,
  returnByValue: true,
});
if (result.result?.exceptionDetails) {
  console.error('page error:', JSON.stringify(result.result.exceptionDetails.exception?.description ?? result.result.exceptionDetails));
  process.exitCode = 1;
} else {
  console.log(JSON.stringify(result.result?.result?.value ?? null, null, 1));
}
if (shot) {
  const png = await call('Page.captureScreenshot', { format: 'png' }, 6000);
  if (png.result?.data) writeFileSync(shot, Buffer.from(png.result.data, 'base64'));
  else console.error('no screenshot:', JSON.stringify(png.error ?? png));
}
ws.close();
