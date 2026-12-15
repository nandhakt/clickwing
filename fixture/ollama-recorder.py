#!/usr/bin/env python3
# CLICKWING_TEST_ONLY. Sits between ClickWing and Ollama to measure a run of make test-engine.
#
#   OLLAMA_HOST=127.0.0.1:11435 ollama serve
#   fixture/ollama-recorder.py <log file> [--no-think]
#   fixture/ollama-recorder.py --self-test
#
# Passes each request on unchanged (--no-think turns thinking off) and logs counts, times, tool
# names, field names and statuses. Never text from the screen or the person.
import http.client
import json
import select
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# The only argument values logged; every other one is logged as its length.
PLAIN = ("op", "ref", "root", "view", "direction", "shape")


def shape(v):
    if isinstance(v, dict):
        return {k: x if k in PLAIN and isinstance(x, str) and len(x) < 40 else shape(x) for k, x in v.items()}
    if isinstance(v, list):
        return [shape(x) for x in v]
    return f"<{len(v)} chars>" if isinstance(v, str) else v


def result(content):
    """A tool result's statuses, without the tree."""
    r = json.loads(content)
    keep = ("op", "status", "tier", "error")
    out = {k: r[k] for k in keep if k in r}
    for s in r.get("results", []):
        out.setdefault("steps", []).append({k: s[k] for k in keep if k in s})
    return out


def entry(q, code, body, secs):
    results = []
    for m in reversed(q["messages"]):
        if m["role"] != "tool":
            break
        results.insert(0, result(m["content"]))
    d = json.loads(body)
    m = d.get("message", {})
    calls = [(c["function"]["name"], shape(c["function"]["arguments"])) for c in m.get("tool_calls") or []]
    return {
        "first": len(q["messages"]) == 2, "num_ctx": q.get("options", {}).get("num_ctx"),
        "results": results, "code": code, "secs": round(secs, 1),
        "prompt": d.get("prompt_eval_count"), "cached": d.get("prompt_eval_cached_count"),
        "out": d.get("eval_count"), "done": d.get("done_reason"),
        "think_chars": len(m.get("thinking") or ""), "calls": calls,
    }


def recorder(port, upstream, log, no_think=False):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("content-length", 0)))
            chat = json.loads(body) if self.path == "/api/chat" else None
            if chat and no_think:
                chat["think"] = False
                body = json.dumps(chat).encode()
            start, up = time.time(), http.client.HTTPConnection("127.0.0.1", upstream)
            try:
                up.request("POST", self.path, body, {"content-type": "application/json"})
                # Ollama runs one request at a time and drops one whose caller hangs up. So when
                # ClickWing hangs up, hang up too: held open, it would block the next request.
                ready, _, _ = select.select([self.connection, up.sock], [], [])
                if up.sock not in ready:
                    log({"gone": True, "secs": round(time.time() - start, 1)})
                    self.close_connection = True
                    return
                res = up.getresponse()
                answer = res.read()
            finally:
                up.close()
            if chat:
                log(entry(chat, res.status, answer, time.time() - start))
            self.send_response(res.status)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(answer)))
            self.end_headers()
            self.wfile.write(answer)

    return ThreadingHTTPServer(("127.0.0.1", port), Handler)


def self_test():
    """A caller that hangs up frees the model at once, and no text reaches the log."""
    freed, busy = threading.Event(), threading.Event()

    class Model(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            q = json.loads(self.rfile.read(int(self.headers["content-length"])))
            if q["messages"][-1]["content"] == "slow":
                busy.set()
                if select.select([self.connection], [], [], 10)[0]:
                    freed.set()
                return
            call = {"function": {"name": "act", "arguments": {"steps": [{"op": "type", "text": "SECRET"}]}}}
            body = json.dumps({"prompt_eval_count": 7, "message": {"content": "SECRET", "tool_calls": [call]}})
            self.send_response(200)
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body.encode())

    logged = []
    model = ThreadingHTTPServer(("127.0.0.1", 0), Model)
    rec = recorder(0, model.server_port, logged.append)
    for s in (model, rec):
        threading.Thread(target=s.serve_forever, daemon=True).start()

    def ask(*messages):
        c = http.client.HTTPConnection("127.0.0.1", rec.server_port, timeout=10)
        c.request("POST", "/api/chat", json.dumps({"messages": messages}))
        return c

    slow = ask({"role": "user", "content": "slow"})
    assert busy.wait(5), "the request never reached the model"
    slow.close()
    assert freed.wait(5), "the abandoned request was held open"

    tree = json.dumps({"status": "executed", "untrusted_ui_content": "SECRET"})
    answer = ask({"role": "user", "content": "SECRET"}, {"role": "tool", "content": tree}).getresponse()
    assert json.loads(answer.read())["message"]["content"] == "SECRET", "not passed on unchanged"
    assert logged[0]["gone"] and logged[1]["prompt"] == 7
    assert logged[1]["results"] == [{"status": "executed"}]
    assert "SECRET" not in json.dumps(logged), "text reached the log"
    print("ollama-recorder: ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    else:
        with open(sys.argv[1], "a", buffering=1) as f:
            write = lambda e: f.write(json.dumps({"at": time.strftime("%T"), **e}) + "\n")
            recorder(11434, 11435, write, "--no-think" in sys.argv).serve_forever()
