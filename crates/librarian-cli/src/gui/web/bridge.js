"use strict";
const channel = (() => {
  const mac = window.webkit?.messageHandlers?.desk;
  let key = "";
  let serial = 0, pendingSetup = null;
  let session = new AbortController();
  let timer;
  let checking = false;
  const lost = () => {
    clearTimeout(timer);
    checking = false;
    session.abort();
    session = new AbortController();
    key = "";
    window.dispatchEvent(new Event("library:locked"));
  };
  async function post(endpoint, body) {
    const {signal} = session;
    const headers = {"Content-Type": "application/json"};
    if (endpoint === "/request") headers.Authorization = "Bearer " + key;
    let res;
    try {
      res = await fetch(endpoint, {method:"POST",signal,redirect:"error",credentials:"omit",cache:"no-store", headers, body:JSON.stringify(body)});
    } catch {
      signal.throwIfAborted();
      throw Error("The local connection stopped. Check the terminal and the queue before repeating a change.");
    }
    signal.throwIfAborted();
    if (res.status === 401) {
      if (endpoint === "/pair") throw Error("Check the eight digits. For a fresh code, press Return in the terminal.");
      lost();
      throw Error("The connection expired. Pair again to continue.");
    }
    if (!res.ok) throw Error(res.status === 413 ? "That request is too large." : "The local host declined this request. Check the queue before repeating a change.");
    const reply = await res.json();
    signal.throwIfAborted();
    return reply;
  }
  function schedule() {
    clearTimeout(timer);
    if (key && !document.hidden) timer = setTimeout(check, 10000);
  }
  async function check() {
    if (!key || checking || document.hidden) return;
    const active = session;
    checking = true;
    try {
      await post("/request",{id:++serial,action:"connection",params:{}});
    } catch {
      if (active === session) lost();
    } finally {
      if (active === session) { checking = false; schedule(); }
    }
  }
  if (!mac) {
    window.addEventListener("pagehide",lost);
    document.addEventListener("visibilitychange",check);
  }
  return Object.freeze({
    native: !!mac,
    get pendingSetup(){return pendingSetup},
    choose: kind => mac.postMessage({choose:kind}),
    reveal: path => mac.postMessage({reveal:path}),
    async pair(code) {
      const {signal} = session;
      const reply = await post("/pair",code);
      signal.throwIfAborted();
      key = reply.key;
      schedule();
    },
    async call(action,params) {
      if (action === "setup_key" || (action === "secure_key" && !mac)) throw Error("Enter the API key in the secure sheet of the Librarian app on this Mac.");
      if (!mac && !key) throw Error("Enter a new code from the terminal to reconnect.");
      const {signal} = session;
      const id = ++serial;
      const input = {id,action,params};
      const reply = mac ? await mac.postMessage(input) : await post("/request",input);
      signal.throwIfAborted();
      if (reply.id !== id) throw Error("Unexpected reply. Check the library before retrying.");
      if (mac && Object.hasOwn(reply,"pending_setup"))pendingSetup=reply.pending_setup;
      if (reply.error) throw Error(reply.error);
      if (action === "disconnect") lost();
      return reply.result;
    }
  });
})();
