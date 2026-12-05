// C ABI の実 wasm を、native/Java と同じ golden で検証する。
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
const [wasm, fixture, check] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(wasm), {});
const { memory, ubnfc_editor_alloc: alloc, ubnfc_editor_free: free, ubnfc_editor_request: request } = instance.exports;
function exchange(bytes) {
  const ptr = alloc(bytes.length);
  assert.notEqual(ptr, 0);
  new Uint8Array(memory.buffer, ptr, bytes.length).set(bytes);
  const packed = request(ptr, bytes.length);
  const outPtr = Number(packed & 0xffffffffn), length = Number(packed >> 32n);
  try { return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(memory.buffer, outPtr, length))); }
  finally { free(outPtr, length); free(ptr, bytes.length); }
}
for (const row of JSON.parse(readFileSync(fixture, 'utf8'))) {
  assert.deepEqual(exchange(new TextEncoder().encode(JSON.stringify(row.request))), row.expected, JSON.stringify(row.request));
}
if (check === '--check-json-depth') {
  const diagnose = text => exchange(new TextEncoder().encode(JSON.stringify({ method: 'diagnostics', text })));
  const nesting = 2000;
  const limited = diagnose('['.repeat(nesting) + '0' + ']'.repeat(nesting));
  assert.equal(limited.length, 1);
  const [diagnostic] = limited;
  assert.equal(diagnostic.kind, 'syntax');
  assert.match(diagnostic.message, /maximum parse depth exceeded/);
  assert.ok(diagnostic.rangeCp[0] > 0 && diagnostic.rangeCp[0] < nesting);
  assert.deepEqual(diagnose('0'), []);
}
for (const input of ['{', '{"method":"unknown","text":""}', '{"method":"hover","text":"","cursor":-1}'])
  assert.ok(exchange(new TextEncoder().encode(input)).error);
assert.ok(exchange(Uint8Array.of(255)).error);
assert.equal(alloc(0), 0);
assert.equal(alloc(16 * 1024 * 1024 + 1), 0);
free(0, 0);
console.log('wasm C ABI と共通 golden: 成功');
