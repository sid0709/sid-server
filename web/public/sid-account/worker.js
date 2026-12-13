// Sid's account key code (crates/account-web in the Sid repository, built by web/scripts/account-wasm.mjs) runs here,
// off the page's thread: Argon2id takes a moment, longer on a phone. The page posts {id, request} and gets {id, answer},
// where answer is {ok: ...} or {error: "..."}. The password goes into the module and the keys made from it stay there.

let ready;
let wasm;

function random(pointer, length) {
  for (let at = 0; at < length; at += 65536) {
    crypto.getRandomValues(new Uint8Array(wasm.memory.buffer, pointer + at, Math.min(65536, length - at)));
  }
}

function load() {
  ready ??= fetch("/sid-account/sid-account.wasm", { cache: "no-cache" })
    .then((response) => {
      if (!response.ok) throw new Error(`The key code did not load (HTTP ${response.status}).`);
      return response.arrayBuffer();
    })
    .then((bytes) => WebAssembly.instantiate(bytes, { sid: { random } }))
    .then(({ instance }) => {
      wasm = instance.exports;
    });
  return ready;
}

function call(request) {
  const input = new TextEncoder().encode(JSON.stringify(request));
  const pointer = wasm.sid_alloc(input.length);
  new Uint8Array(wasm.memory.buffer, pointer, input.length).set(input);
  const where = wasm.sid_call(pointer, input.length);
  // Zero the request (it holds the password) before giving the buffer back.
  new Uint8Array(wasm.memory.buffer, pointer, input.length).fill(0);
  wasm.sid_free(pointer, input.length);
  input.fill(0);
  const at = Number(where >> 32n);
  const length = Number(where & 0xffffffffn);
  const answer = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, at, length)));
  wasm.sid_free(at, length);
  return answer;
}

function explain(error) {
  const text = String(error && error.message ? error.message : error);
  if (/wasm-unsafe-eval|Content Security Policy|CompileError/i.test(text)) {
    return "This page's security settings do not let its key code run yet. Create the account in the Sid app for now.";
  }
  return text;
}

self.onmessage = async ({ data }) => {
  try {
    await load();
    self.postMessage({ id: data.id, answer: call(data.request) });
  } catch (error) {
    ready = undefined;
    self.postMessage({ id: data.id, answer: { error: explain(error) } });
  }
};
