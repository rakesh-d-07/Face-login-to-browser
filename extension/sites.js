// Sites to lock. Subdomains are included.
const SITES = ["instagram.com", "web.whatsapp.com", "snapchat.com"];
<<<<<<< HEAD
const UNLOCK_MINUTES = 5;

function isLocked(url) {
  try {
    const { protocol, hostname } = new URL(url);
    return (protocol === "https:" || protocol === "http:") &&
      SITES.some((site) => hostname === site || hostname.endsWith("." + site));
  } catch {
    return false;
=======

// Which locked site an address belongs to, or undefined.
function siteOf(url) {
  try {
    const { protocol, hostname } = new URL(url);
    if (protocol !== "https:" && protocol !== "http:") return undefined;
    return SITES.find((s) => hostname === s || hostname.endsWith("." + s));
  } catch {
    return undefined;
>>>>>>> 6660661 (New)
  }
}
