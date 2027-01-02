<<<<<<< HEAD
<<<<<<< HEAD
if (typeof importScripts === "function") importScripts("sites.js"); // Firefox loads it from the manifest

async function guard(tabId, url) {
  if (!url || !isLocked(url)) return;
  const { until = 0 } = await chrome.storage.session.get("until");
  if (Date.now() < until) return;
  const page = chrome.runtime.getURL("lock.html") + "?url=" + encodeURIComponent(url);
  await chrome.tabs.update(tabId, { url: page });
}

async function guardAll() {
  for (const tab of await chrome.tabs.query({})) await guard(tab.id, tab.url);
}

chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
  if (change.url || change.status === "loading") guard(tabId, change.url || tab.url);
});
chrome.tabs.onActivated.addListener(async ({ tabId }) => {
  const tab = await chrome.tabs.get(tabId);
  guard(tabId, tab.url);
});
chrome.alarms.onAlarm.addListener(guardAll);
chrome.runtime.onStartup.addListener(guardAll);
chrome.runtime.onInstalled.addListener(guardAll);
=======
const api = globalThis.browser ?? globalThis.chrome;
if (typeof importScripts === "function") importScripts("sites.js"); // Firefox loads it from the manifest

const LOCK_PAGE = api.runtime.getURL("lock.html");
const lockUrl = (url) => LOCK_PAGE + "?url=" + encodeURIComponent(url);

// Run one job at a time so two tab events cannot overwrite each other.
let queue = Promise.resolve();
const run = (job) => (queue = queue.then(job).catch(console.error));

// The address a tab is on, or (on the lock page) is waiting to open.
function addressOf(tab) {
  const url = tab.pendingUrl || tab.url || "";
  return url.startsWith(LOCK_PAGE) ? new URL(url).searchParams.get("url") || "" : url;
}

async function getUnlocked() {
  const { unlocked = [] } = await api.storage.session.get("unlocked");
  return unlocked;
}

// Lock every site that no longer has a tab.
async function prune() {
  const unlocked = await getUnlocked();
  const open = (await api.tabs.query({})).map((tab) => siteOf(addressOf(tab)));
  await api.storage.session.set({ unlocked: unlocked.filter((s) => open.includes(s)) });
}

async function guard(tabId, url) {
  const site = url && siteOf(url);
  if (!site || (await getUnlocked()).includes(site)) return;
  await api.tabs.update(tabId, { url: lockUrl(url) });
}

async function unlockSite(url, fromTab) {
  const site = siteOf(url);
  if (!site) return;
  await api.storage.session.set({ unlocked: [...new Set([...(await getUnlocked()), site])] });
  // Other tabs waiting on the lock page for this site open too.
  for (const tab of await api.tabs.query({})) {
    if (tab.id !== fromTab && (tab.url || "").startsWith(LOCK_PAGE) && siteOf(addressOf(tab)) === site) {
      await api.tabs.update(tab.id, { url: addressOf(tab) });
=======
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
>>>>>>> a96ee73 (Rakesh D updates)
    }
  }
}

<<<<<<< HEAD
api.runtime.onMessage.addListener((message, sender, reply) => {
  if (message.type !== "unlock" || !(sender.url || "").startsWith(LOCK_PAGE)) return false;
  run(() => unlockSite(message.url, sender.tab?.id)).then(() => reply(true));
  return true;
});

api.tabs.onUpdated.addListener((tabId, change, tab) => {
  if (!change.url && change.status !== "loading") return;
  run(async () => {
    await prune();
    await guard(tabId, change.url || tab.url);
  });
});
api.tabs.onRemoved.addListener(() => run(prune));
api.tabs.onReplaced?.addListener(() => run(prune));
api.tabs.onActivated.addListener(({ tabId }) =>
  run(async () => guard(tabId, (await api.tabs.get(tabId)).url)));

async function guardAll() {
  await prune();
  for (const tab of await api.tabs.query({})) await guard(tab.id, tab.url);
}
api.runtime.onStartup.addListener(() => run(guardAll));
api.runtime.onInstalled.addListener(() => run(guardAll));
>>>>>>> 6660661 (New)
=======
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
>>>>>>> a96ee73 (Rakesh D updates)
