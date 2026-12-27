#!/usr/bin/env bash
# Usage: bash qa/macos.sh /absolute/path/to/everythingcli.app
# EVERYTHINGCLI_QA_GUI=auto (CI with Aqua), required (must render), or skip.
set -euo pipefail
if [[ $# -ne 1 || "$1" != /* || ! -d "$1" ]]; then
  echo 'Usage: bash qa/macos.sh /absolute/path/to/everythingcli.app' >&2
  exit 2
fi
if [[ "$(uname -s)" != Darwin ]]; then
  echo 'This smoke test requires a native macOS runner.' >&2
  exit 2
fi
python3 --version
exec python3 -IB - "$1" <<'PY'
import ctypes
import json
import os
from pathlib import Path
import plistlib
import signal
import subprocess
import sys
import tempfile
import time


def check(label, valid):
    if not valid:
        raise SystemExit(f"FAIL {label}")
    print(f"PASS {label}", flush=True)


def run_json(command, **kwargs):
    try:
        proc = subprocess.run(command, capture_output=True, text=True,
                              encoding="utf-8", timeout=20, **kwargs)
        items = [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]
    except (subprocess.TimeoutExpired, OSError, ValueError) as err:
        raise SystemExit(f"Process or JSON error: {type(err).__name__}") from None
    if not items or not all(isinstance(item, dict) for item in items):
        raise SystemExit("Expected JSON objects on stdout")
    return proc.returncode, items


def cli(*args, error=None):
    rc, items = run_json([str(tool), "--json", *args], cwd=root, env=env)
    response = items[0]
    if len(items) != 1:
        raise SystemExit("Expected one JSON response from CLI")
    if error is not None:
        valid = (rc != 0 and response.get("ok") is False
                 and response.get("error", {}).get("code") == error)
    else:
        valid = rc == 0 and response.get("ok") is True
    if not valid:
        raise SystemExit(f"Unexpected CLI result: {args[0]} exit={rc}, expected={error or 'ok'}")
    return response


def check_mcp():
    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize",
         "params": {"protocolVersion": "2025-03-26", "capabilities": {},
                    "clientInfo": {"name": "qa", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
    ]
    body = "".join(json.dumps(message) + "\n" for message in messages)
    rc, replies = run_json([str(tool), "mcp"], input=body, env=env, cwd=root)
    check("M01 MCP stdio and notification", rc == 0 and
          [item.get("id") for item in replies] == [1, 2] and
          all(item.get("jsonrpc") == "2.0" for item in replies))
    info = replies[0].get("result", {})
    check("M02 MCP handshake", info.get("serverInfo", {}).get("name") == "everythingcli"
          and info.get("protocolVersion") == "2025-03-26")
    tools = replies[1].get("result", {}).get("tools", [])
    check("M03 launch is the only advertised action",
          [entry.get("name") for entry in tools] == ["labels__launch"])


def check_sample_launch():
    if not (os.environ.get("CI") == "true"
            and os.environ.get("GITHUB_ACTIONS") == "true"
            and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
            and os.environ.get("EVERYTHINGCLI_QA_GUI") == "required"):
        print("SKIP G02 sample launch: restricted to required GUI on GitHub-hosted CI")
        return
    if not has_gui_session():
        raise SystemExit("FAIL G02 GUI session unavailable")

    # Inspect only the PID returned by this invocation. No AX, AppleScript,
    # application-name lookup, or process-wide termination.
    pidpath = ctypes.CDLL("/usr/lib/libproc.dylib").proc_pidpath
    pidpath.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
    pidpath.restype = ctypes.c_int

    def identity(pid):
        buf = ctypes.create_string_buffer(4096)
        if pidpath(pid, buf, len(buf)) <= 0:
            return None
        executable = Path(os.fsdecode(buf.value)).resolve()
        if executable != helper.resolve():
            return None
        start = subprocess.run(
            ["/bin/ps", "-p", str(pid), "-o", "lstart="], text=True,
            env={**env, "LC_ALL": "C"}, capture_output=True, timeout=5,
        )
        if start.returncode or not start.stdout.strip():
            return None
        return time.mktime(time.strptime(start.stdout.strip(), "%a %b %d %H:%M:%S %Y"))

    # ps reports start time rounded down to whole seconds.
    earliest = int(time.time())
    reply = cli("labels", "launch")
    pid = reply.get("pid")
    if type(pid) is not int or not 1 < pid < 2**31:
        raise SystemExit("FAIL G02 invalid launch PID")
    started = identity(pid)
    if started is None or started < earliest:
        raise SystemExit("FAIL G02 PID is not the newly launched packaged example")
    time.sleep(0.8)
    if identity(pid) != started:
        raise SystemExit("FAIL G02 sample exited early or identity changed")
    os.kill(pid, signal.SIGTERM)
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if identity(pid) != started:
            check("G02 authorized launch, packaged executable and scoped exit", True)
            return
        time.sleep(0.2)
    raise SystemExit("FAIL G02 sample did not exit after SIGTERM")


def has_gui_session():
    result = subprocess.run(["/bin/launchctl", "print", f"gui/{os.getuid()}"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)
    return result.returncode == 0


def check_render():
    mode = os.environ.get("EVERYTHINGCLI_QA_GUI", "auto")
    if mode not in ("auto", "required", "skip"):
        raise SystemExit("EVERYTHINGCLI_QA_GUI must be auto, required or skip")
    if mode == "skip" or (mode == "auto" and os.environ.get("CI") not in ("true", "1")):
        print("SKIP G01 desktop render: not a CI GUI run")
        return
    if not has_gui_session():
        if mode == "required":
            raise SystemExit("FAIL G01 GUI session unavailable")
        print("SKIP G01 desktop render: no GUI session available")
        return
    marker = home / "smoke-ready.json"
    if marker.exists():
        raise SystemExit("Unexpected pre-existing smoke marker")
    process = subprocess.Popen([str(desktop)], cwd=root,
                               env={**env, "EVERYTHINGCLI_SMOKE_FILE": str(marker)},
                               stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 45
        ready = {}
        while time.monotonic() < deadline:
            if marker.is_file() and not marker.is_symlink():
                try:
                    ready = json.loads(marker.read_text(encoding="utf-8"))
                    break
                except (OSError, ValueError):
                    pass  # A short write is not proof of readiness.
            if process.poll() is not None:
                break
            time.sleep(0.2)
        check("G01 WKWebView first render", isinstance(ready, dict)
              and ready.get("ok") is True and ready.get("platform") == "macos"
              and process.poll() in (None, 0))
    finally:
        # Signal only the directly created child. Never search by app name.
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=10)


bundle = Path(sys.argv[1]).resolve(strict=True)
tool = bundle / "Contents/MacOS/everythingcli"
desktop = bundle / "Contents/MacOS/everythingcli-desktop"
sample = bundle / "Contents/Helpers/LabelDesk.app"
check("P01 packaged binaries", bundle.suffix == ".app" and
      all(path.is_file() and os.access(path, os.X_OK) and bundle in path.resolve().parents
          for path in (tool, desktop)))
with (sample / "Contents/Info.plist").open("rb") as stream:
    binary = plistlib.load(stream)["CFBundleExecutable"]
helper = sample / "Contents/MacOS" / binary
check("P02 embedded example", Path(binary).name == binary and helper.is_file()
      and os.access(helper, os.X_OK) and bundle in helper.resolve().parents
      and helper.resolve().parent == (sample / "Contents/MacOS").resolve()
      and list(bundle.rglob("LabelDesk.app")) == [sample])

qa_root = os.environ.get("EVERYTHINGCLI_QA_ROOT") or os.environ.get("RUNNER_TEMP")
with tempfile.TemporaryDirectory(prefix="everythingcli-qa-", dir=qa_root) as temp:
    root = Path(temp).resolve()
    home, user, tmp = root / "state", root / "user", root / "tmp"
    for directory in (home, user, tmp):
        directory.mkdir(mode=0o700)
    env = {**os.environ, "HOME": str(user), "TMPDIR": str(tmp),
           "EVERYTHINGCLI_HOME": str(home)}
    env.pop("EVERYTHINGCLI_SMOKE_FILE", None)
    doctor = cli("doctor")
    check("C01 isolated local state", Path(doctor["home"]).resolve() == home
          and doctor.get("mode") == "local" and doctor.get("apps") == 0
          and doctor.get("apiKeyRequired") is False)
    scan = cli("scan", str(sample))
    found = [entry for entry in scan["candidates"] if Path(entry["path"]).resolve() == sample]
    check("C02 scan .app, not its internal executable",
          len(found) == 1 and found[0].get("eligible") is True)
    check("C03 scan grants no permissions", cli("apps", "list").get("apps") == [])
    cli("apps", "add", str(sample), "--id", "labels", "--launch", "--yes")
    app = cli("apps", "describe", "labels")
    check("C04 register launch only", Path(app["path"]).resolve() == sample
          and [action["name"] for action in app["actions"]] == ["launch"])
    output = root / "forbidden.png"
    cli("labels", "export-png", "--text", "test", "--out", str(output),
        error="ACTION_UNAVAILABLE")
    check("C05 unauthorized action denied", not output.exists())
    check_mcp()
    check_sample_launch()
    cli("apps", "remove", "labels", "--yes")
    cli("apps", "describe", "labels", error="APP_NOT_REGISTERED")
    check("C06 revoke preserves app", cli("apps", "list").get("apps") == []
          and helper.is_file() and not output.exists())
    check_render()
PY
