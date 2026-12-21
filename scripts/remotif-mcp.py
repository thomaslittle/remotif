#!/usr/bin/env python3
"""A minimal client for `tvctl mcp`, for driving Remotif's MCP tools from a script or a session that
has not loaded the MCP server. It speaks the same stdio JSON-RPC an agent does and follows the
queue-then-poll flow, so every change still goes through preview, native review and Confirm.

    scripts/remotif-mcp.py read_design '{"design":"helios"}'
    scripts/remotif-mcp.py preview_design '{"design":"canvas-lab"}'

Needs the desktop app running with the TV selected (`REMOTIF_E2E=1 REMOTIF_E2E_PORT=47330` in a debug build
lets a test window press Confirm: `e2e("design-confirm")` below, or `nc 127.0.0.1 47330`; the verbs are
`design-confirm` for design reviews (apply_design, undo/clear_design, apply_saved_design),
`options-confirm` for apply_widget_options and `saved-confirm` for save_design/delete_saved_design). Set TVCTL to the
`tvctl` binary (default editor/target/debug/tvctl).
"""
import json, os, socket, subprocess, sys, time

TVCTL = os.environ.get("TVCTL", os.path.join(os.path.dirname(__file__), "..", "editor", "target", "debug", "tvctl"))


class MCP:
    def __init__(self):
        self.p = subprocess.Popen([TVCTL, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.n = 0
        self.rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                "clientInfo": {"name": "remotif-mcp.py", "version": "1"}})
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        self.p.stdin.flush()

    def rpc(self, method, params=None):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params or {}}) + "\n")
        self.p.stdin.flush()
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("tvctl mcp closed")
            d = json.loads(line)
            if d.get("id") == self.n:
                return d

    def raw(self, tool, args=None):
        d = self.rpc("tools/call", {"name": tool, "arguments": args or {}})
        if "error" in d:
            return {"_error": d["error"]}
        r = d["result"]
        text = "".join(c.get("text", "") for c in r.get("content", []))
        try:
            out = json.loads(text)
        except ValueError:
            out = {"_text": text}
        if r.get("isError"):
            out["_isError"] = True
        return out

    def call(self, tool, args=None, wait=60):
        """Calls a tool; when it queues, polls request_status until it settles."""
        out = self.raw(tool, args)
        rid = out.get("request_id")
        if not rid:
            return out
        end = time.time() + wait
        while time.time() < end:
            st = self.raw("request_status", {"request_id": rid})
            if st.get("status") not in ("queued", "running", "processing", None):
                return st
            time.sleep(0.7)
        return {"_timeout": True, "last": out}


def e2e(line, port=47330):
    """Debug-build test channel of an isolated Remotif window (REMOTIF_E2E=1)."""
    s = socket.create_connection(("127.0.0.1", port), timeout=15)
    s.sendall((line + "\n").encode())
    out = s.recv(262144).decode()
    s.close()
    return out.strip()


if __name__ == "__main__":
    tool = sys.argv[1]
    args = json.loads(sys.argv[2]) if len(sys.argv) > 2 else {}
    print(json.dumps(MCP().call(tool, args, wait=float(os.environ.get("REMOTIF_MCP_WAIT", "180"))), indent=1))
