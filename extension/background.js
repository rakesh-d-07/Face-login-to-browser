const LOCK = chrome.runtime.getURL("lock.html");

// The saved copy keeps sites locked even when WinLock is not running.
async function lockedSites() {
  try {
    const reply = await fetch("http://127.0.0.1:47831/sites", { method: "POST" });
    if (!reply.ok) throw new Error();
    const sites = (await reply.text()).split("\n").filter(Boolean);
    await chrome.storage.local.set({ sites });
    return sites;
  } catch {
    return (await chrome.storage.local.get("sites")).sites || [];
  }
}

function siteOf(url, sites) {
  try {
    const { protocol, hostname } = new URL(url);
    const host = hostname.replace(/\.$/, "");
    if (!protocol.startsWith("http")) return;
    return sites.find(s => host === s || host.endsWith("." + s));
  } catch {}
}

const addressOf = tab => {
  const url = tab.pendingUrl || tab.url || "";
  return url.startsWith(LOCK) ? new URL(url).searchParams.get("url") || "" : url;
};

async function check() {
  const sites = await lockedSites();
  const tabs = await chrome.tabs.query({});
  const open = tabs.map(t => siteOf(addressOf(t), sites));
  let { unlocked = [] } = await chrome.storage.session.get("unlocked");
  // A site locks again when its last tab is closed.
  unlocked = unlocked.filter(s => open.includes(s));
  await chrome.storage.session.set({ unlocked });
  for (const tab of tabs) {
    const url = tab.pendingUrl || tab.url || "";
    const site = siteOf(addressOf(tab), sites);
    const onLock = url.startsWith(LOCK);
    if (!onLock && site && !unlocked.includes(site)) {
      await chrome.tabs.update(tab.id, { url: LOCK + "?url=" + encodeURIComponent(url) });
    } else if (onLock && unlocked.includes(site)) {
      await chrome.tabs.update(tab.id, { url: addressOf(tab) });
    }
  }
}

// One job at a time.
let queue = Promise.resolve();
const run = job => (queue = queue.then(job).catch(console.error));

chrome.tabs.onUpdated.addListener((id, change) => (change.url || change.status === "loading") && run(check));
chrome.tabs.onRemoved.addListener(() => run(check));
chrome.runtime.onStartup.addListener(() => run(check));
chrome.runtime.onInstalled.addListener(() => run(check));
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (!(sender.url || "").startsWith(LOCK)) return;
  run(async () => {
    const site = siteOf(message.url, await lockedSites());
    const { unlocked = [] } = await chrome.storage.session.get("unlocked");
    await chrome.storage.session.set({ unlocked: [...unlocked, site] });
    await check();
  }).then(() => reply(true));
  return true;
});
