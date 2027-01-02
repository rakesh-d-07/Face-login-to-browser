<<<<<<< HEAD
const SERVICE = "http://127.0.0.1:47831";
const button = document.getElementById("unlock");
const status = document.getElementById("status");
const preview = document.getElementById("preview");
const target = new URLSearchParams(location.search).get("url");
let checking = false;

async function showPreview() {
  while (checking) {
    try {
      const response = await fetch(SERVICE + "/frame", { method: "POST" });
      if (response.status === 200) {
        const old = preview.src;
        preview.src = URL.createObjectURL(await response.blob());
        preview.hidden = false;
        if (old) URL.revokeObjectURL(old);
      }
    } catch {
      return;
    }
    await new Promise((done) => setTimeout(done, 70));
  }
}

button.addEventListener("click", async () => {
  button.disabled = true;
  status.textContent = "Starting camera...";
  checking = true;
  showPreview();
  try {
    const response = await fetch(SERVICE + "/auth", { method: "POST" });
    const reply = await response.json();
    if (reply.ok === true) {
      const until = Date.now() + UNLOCK_MINUTES * 60000;
      await chrome.storage.session.set({ until });
      chrome.alarms.create("relock", { when: until });
      if (target && isLocked(target)) location.replace(target);
      return;
    }
    status.textContent = "Not unlocked. Try again.";
  } catch (error) {
    status.textContent = "Cannot reach RustFace. Run once in a terminal: rustface allow " + location.origin;
  } finally {
    checking = false;
    preview.hidden = true;
  }
  button.disabled = false;
});
=======
const $ = id => document.getElementById(id);
$("form").onsubmit = async event => {
  event.preventDefault();
  try {
    const reply = await fetch("http://127.0.0.1:47831/unlock", { method: "POST", body: $("pin").value });
    $("pin").value = "";
    if (!reply.ok) return ($("message").textContent = await reply.text());
    await chrome.runtime.sendMessage({ url: new URLSearchParams(location.search).get("url") });
  } catch {
    $("message").textContent = "Open WinLock and press Start lock first.";
  }
};
>>>>>>> a96ee73 (Rakesh D updates)
