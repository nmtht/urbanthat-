"""MCP 14j smoke against the actual executable; no API account needed."""
import argparse
import json
import os
import pathlib
import socket
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
modes = parser.add_mutually_exclusive_group(required=True)
modes.add_argument("--smoke", help="path to native binary")
modes.add_argument("--config", type=pathlib.Path, help="copied local MCP config; do not commit")
parser.add_argument("--review-park", action="store_true", help="stage a small park in a disposable project")
args = parser.parse_args()
if args.smoke:
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    cfg = {"command": args.smoke, "args": ["--mcp-live"], "env": {
        "URBANTHAT_PORT": str(sock.getsockname()[1]), "URBANTHAT_SESSION": "offline-fixture"}}
    sock.close()
else:
    cfg = json.loads(args.config.read_text(encoding="utf-8"))["mcpServers"]["urbanthat"]

def run(modern):
    proc = subprocess.Popen([cfg["command"], *cfg.get("args", [])],
        env={**os.environ, **cfg.get("env", {})}, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, text=True, encoding="utf-8")
    seq = 0
    def call(method, params=None):
        nonlocal seq
        seq += 1
        params = dict(params or {})
        if modern:
            params["_meta"] = {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": seq, "method": method,
                                     "params": params}) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["id"] == seq
        return result
    def tool(name, arguments=None):
        data = call("tools/call", {"name": name, "arguments": arguments or {}})["result"]
        if data.get("isError"):
            raise RuntimeError(data["content"][0]["text"])
        return data["structuredContent"]
    try:
        if modern:
            assert call("server/discover", {"clientCapabilities": {}})["result"]["resultType"] == "complete"
        else:
            assert call("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                "clientInfo": {"name": "urbanthat-walkthrough", "version": "1"}})["result"]["protocolVersion"] == "2025-11-25"
            proc.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            proc.stdin.flush()
        names = {t["name"] for t in call("tools/list")["result"]["tools"]}
        assert "project_selection" in names and "proposal_status" in names
        assert "apply" not in names and "execute" not in names
        assert call("tools/call", {"name": "apply"})["error"]["code"] == -32602
        if args.smoke:
            assert call("tools/call", {"name": "project_snapshot"})["result"]["isError"]
        else:
            snapshot = tool("project_snapshot")
            print("Counts:", snapshot["counts"])
            rev = snapshot["revision"]
            print("Selection:", tool("project_selection", {"revision": rev})["selected"])
            print("Nearby territory:", tool("project_geometry", {
                "revision": rev, "layer": "territory", "limit": 5, "bbox": [-200, -200, 200, 200]}))
            if args.review_park:
                proposal = tool("propose_geometry", {"revision": rev,
                    "ops": [{"kind": "park", "name": "MCP walkthrough", "size": [30, 40]}]})
                assert proposal["status"] == "preview_only" and not proposal["applied"]
                print("Review in the editor:", proposal)
                input("Apply locally or discard; press Enter when done: ")
                print(tool("proposal_status", {"proposal_id": proposal["proposal_id"]}))
        print("OK", "2026-07-28" if modern else "2025-11-25")
    finally:
        proc.stdin.close()
        proc.wait(timeout=15)

run(False)
if args.smoke:
    run(True)
