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
