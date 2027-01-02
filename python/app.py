"""WinLock window in Python. It uses the HTML and CSS in ../ui."""
import base64, json, os, re, secrets, subprocess, sys, time, webbrowser
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from argon2 import PasswordHasher
from argon2.exceptions import VerificationError

ROOT = Path(__file__).resolve().parent.parent
WINDOWS = sys.platform == "win32"
FOLDER = Path(os.environ["ProgramData"], "WinLock") if WINDOWS else Path.home() / ".config/winlock"
CONFIG = FOLDER / "config.dat"
NEVER = {"explorer.exe", "winlogon.exe", "csrss.exe", "services.exe", "lsass.exe",
         "svchost.exe", "dwm.exe", "conhost.exe", "winlock.exe"}
LIST_APPS = r'''[Console]::OutputEncoding=[Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing
$s = New-Object -ComObject WScript.Shell
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu","$env:APPDATA\Microsoft\Windows\Start Menu" -Recurse -Filter *.lnk |
ForEach-Object { $t = $s.CreateShortcut($_.FullName).TargetPath; if ($t -like '*.exe') { $i = ''
try { $m = New-Object IO.MemoryStream; [Drawing.Icon]::ExtractAssociatedIcon($t).ToBitmap().Save($m, [Drawing.Imaging.ImageFormat]::Png); $i = [Convert]::ToBase64String($m.ToArray()) } catch {}
"$($_.BaseName)|$t|$i" } }'''


def linux_icon(name):
    places = [Path(name)] if name.startswith("/") else [
        f for pattern in ("icons/*/48x48*/apps/", "icons/*/scalable/apps/", "icons/*/*/apps/", "pixmaps/")
        for kind in (".png", ".svg") for f in Path("/usr/share").glob(pattern + name + kind)]
    for file in places:
        kind = {".png": "png", ".svg": "svg+xml"}.get(file.suffix)
        if kind and file.is_file():
            return f"data:image/{kind};base64," + base64.b64encode(file.read_bytes()).decode()
    return ""


def installed_apps(locked):
    found = {}
    if WINDOWS:
        out = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", LIST_APPS],
                             capture_output=True, encoding="utf-8", errors="replace").stdout
        for line in out.splitlines():
            name, path, icon = (line.split("|") + ["", ""])[:3]
            exe = path.strip().rsplit("\\", 1)[-1].lower()
            if exe and exe not in NEVER and not exe.startswith("unins"):
                found.setdefault(exe, (name, icon and "data:image/png;base64," + icon))
    else:  # Linux: for trying the window only
        for file in Path("/usr/share/applications").glob("*.desktop"):
            name = re.search(r"^Name=(.+)$", file.read_text(errors="replace"), re.M)
            if name:
                icon = re.search(r"^Icon=(.+)$", file.read_text(errors="replace"), re.M)
                found[file.stem] = (name.group(1), linux_icon(icon.group(1)) if icon else "")
    for exe in locked:
        found.setdefault(exe, (exe, ""))
    return [{"exe": e, "name": n, "icon": i} for e, (n, i) in sorted(found.items(), key=lambda x: x[1][0].lower())]


def load():
    return json.loads(CONFIG.read_text())


def store(config):
    temp = FOLDER / "config.tmp"
    temp.write_text(json.dumps(config))
    temp.replace(CONFIG)


def create_pin(pin):
    if len(pin) < 6:
        raise ValueError("Use at least 6 characters.")
    FOLDER.mkdir(parents=True, exist_ok=True)
    if WINDOWS:  # administrators only, then hidden
        subprocess.run(["icacls", str(FOLDER), "/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F",
                        "*S-1-5-18:(OI)(CI)F"], check=True, capture_output=True)
        subprocess.run(["attrib", "+h", "+s", str(FOLDER)], check=True)
    else:
        FOLDER.chmod(0o700)
    store({"pin_hash": PasswordHasher().hash(pin), "apps": [], "sites": [],
           "wrong": 0, "blocked_until": 0})


def verify(pin):
    config = load()
    wait = config["blocked_until"] - int(time.time())
    if wait > 0:
        raise ValueError(f"Too many tries, wait {wait} seconds.")
    config["wrong"] += 1
    if config["wrong"] >= 5:
        config.update(wrong=0, blocked_until=int(time.time()) + 60)
    store(config)
    try:
        PasswordHasher().verify(config["pin_hash"], pin)
    except VerificationError:
        raise ValueError("Wrong PIN.")
    config.update(wrong=0, blocked_until=0)
    store(config)
    return config


class Api:
    def __init__(self):
        self._signed_in = False

    def send(self, text):
        try:
            return self._handle(json.loads(text))
        except Exception as error:
            return {"message": str(error)}

    def _handle(self, request):
        cmd = request.get("cmd")
        if cmd == "ready":
            return {"screen": "pin", "setup": not CONFIG.exists()}
        if cmd == "pin":
            if not CONFIG.exists():
                create_pin(request["pin"])
            config = verify(request["pin"])
            self._signed_in = True
            return {"screen": "home", "apps": installed_apps(config["apps"]),
                    "locked": config["apps"], "sites": config["sites"]}
        if not self._signed_in:
            raise ValueError("Enter your PIN first.")
        if cmd == "save":
            config = verify(request.get("pin", ""))
            config["apps"] = sorted({a.lower() for a in request["apps"]} - NEVER)
            config["sites"] = sorted({s for s in request["sites"] if re.fullmatch(r"[a-z0-9.-]+", s)})
            store(config)
            return {"message": "Saved."}
        if cmd == "start":
            exe = ROOT / "target/release/winlock.exe"
            if not (WINDOWS and exe.exists()):
                raise ValueError("Build the Rust lock on Windows first: cargo build --release")
            subprocess.Popen([str(exe), "on"], creationflags=subprocess.CREATE_NEW_CONSOLE)
            return {"message": "Type your PIN in the black window."}
        raise ValueError("Unknown request.")


def page():
    html = (ROOT / "ui/index.html").read_text(encoding="utf-8")
    css = (ROOT / "ui/style.css").read_text(encoding="utf-8")
    html = html.replace('<link rel="stylesheet" href="style.css">', f"<style>{css}</style>")
    # Connect the page's messages to Python.
    return html.replace('send({ cmd: "ready" });', '''window.ipc = { postMessage: t => pywebview.api.send(t).then(receive) };
window.addEventListener("pywebviewready", () => send({ cmd: "ready" }));''')


def browser():
    """Shows the same page in your web browser, without Qt."""
    api, token = Api(), secrets.token_urlsafe(16)
    html = (page_file("ui/index.html")
            .replace('<link rel="stylesheet" href="style.css">', f"<style>{page_file('ui/style.css')}</style>")
            .replace('send({ cmd: "ready" });', '''window.ipc = { postMessage: t => fetch("/api",
  { method: "POST", headers: { "X-Token": "TOKEN" }, body: t }).then(r => r.json()).then(receive) };
send({ cmd: "ready" });''').replace("TOKEN", token))

    class Handler(BaseHTTPRequestHandler):
        def reply(self, kind, text):
            # Refuse other host names, so no website can read this page.
            if self.headers.get("Host") != address:
                return self.send_error(403)
            data = text.encode()
            self.send_response(200)
            self.send_header("Content-Type", kind + "; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            self.reply("text/html", html)

        def do_POST(self):
            if self.headers.get("X-Token") != token:
                return self.send_error(403)
            body = self.rfile.read(int(self.headers.get("Content-Length", 0))).decode()
            self.reply("application/json", json.dumps(api.send(body)))

        def log_message(self, *args):
            pass

    server = HTTPServer(("127.0.0.1", 0), Handler)
    address = f"127.0.0.1:{server.server_port}"
    print(f"Open http://{address} (press Ctrl+C here to stop)")
    webbrowser.open(f"http://{address}")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


def page_file(name):
    return (ROOT / name).read_text(encoding="utf-8")


if __name__ == "__main__":
    if "--browser" in sys.argv:
        browser()
    else:
        import webview
        webview.create_window("WinLock", html=page(), js_api=Api(), width=820, height=640)
        webview.start()
