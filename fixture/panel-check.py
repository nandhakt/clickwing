#!/usr/bin/env python3
# CLICKWING_TEST_ONLY. The checks of ClickWing's trusted panels that need a person's own clicks:
# AT-07, AT-08, AT-19, AT-29 and bringing Safari forward. `make panel-check` runs it.
#
# A stand-in model on loopback asks for the steps; no plan, key or network is used. It knows one
# word for each check, typed in ClickWing's request panel, and says here what to do and whether
# the check passed. It prints nothing that was on the screen.
import json
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parent.parent
PORT = 8791
LOG = Path.home() / "Library/Logs/ClickWing/actions.jsonl"
POSTER = "build/PostInput.app/Contents/MacOS/PostInput"
TEXT = "Hello, café 日本 नमस्ते"
BUNDLE = next(x.split("=")[1].strip() for x in (ROOT / "App.xcconfig").read_text().splitlines() if x.startswith("BUNDLE_ID"))
NOTES = f"{BUNDLE}.fixture.notes"


def front():
    ask = lambda *a: subprocess.run(["lsappinfo", *a], capture_output=True, text=True).stdout.strip()
    return ask("info", "-only", "bundleid", ask("front")).split("=")[-1].strip('"')


def bring(bundle):
    subprocess.run(["open", "-b", bundle])
    for _ in range(20):
        if front() == bundle:
            return
        time.sleep(0.1)


def find(node, name, role=None):
    if node.get("name") == name and node.get("ref_id") and role in (None, node.get("role")):
        return node["ref_id"]
    return next((r for c in node.get("children", []) if (r := find(c, name, role))), None)


def tree(result):
    return json.loads((result.get("untrusted_ui_content") or {}).get("tree") or "{}")


def status(result):
    return (result.get("results") or [result])[-1].get("status")


# Each check is a generator: it yields a tool call, is sent the result, and returns the verdict.
def observe(app):
    return tree((yield "observe", {"app": app}))


def outlined(node):
    """The refs of the parts that a big window's outline leaves out, except the items of a sidebar."""
    if node.get("children_count") and node.get("ref_id") and node.get("role") != "treeitem":
        yield node["ref_id"]
    for c in node.get("children", []):
        yield from outlined(c)


def look(app, name):
    """Reads the app, and then the outlined parts until `name` is found, as a model would."""
    pages = [(yield from observe(app))]
    todo = list(outlined(pages[0]))
    while todo and not find({"children": pages}, name):
        pages.append(tree((yield "observe", {"app": app, "root": todo.pop(0)})))
        todo += outlined(pages[-1])
    return {"children": pages}


def act(**step):
    return (yield "act", {"steps": [step]})


def close_sheet():
    """A turn that was cut off leaves FixtureApp's sheet open, and then nothing can be typed below it."""
    if cancel := find((yield from observe("FixtureApp")), "Cancel", "button"):
        yield from act(op="click", ref=cancel)
        time.sleep(0.7)


def open_sheet():
    """FixtureApp's sheet, whose Send is the default button. Gives Send's ref."""
    bring(NOTES)
    yield from close_sheet()
    page = yield from observe("FixtureApp")
    yield from act(op="click", ref=find(page, "Open sheet"))
    time.sleep(0.7)
    return find((yield from observe("FixtureApp")), "Send", "button")


def answers(since):
    """Who answered a confirmation since then, or tried to, as ClickWing's own log has it."""
    lines = [json.loads(x) for x in LOG.read_text().splitlines()]
    return [x for x in lines if x.get("event") == "panel_answer" and x["panel"] == "confirm" and x["ts"] >= since * 1000]


def send(want, reason, by):
    """Clicks Send. The confirmation must end as `want`, and the log must say that `by` ended it."""
    ref = yield from open_sheet()
    asked = time.time()
    result = yield from act(op="click", ref=ref, reason=reason)
    how = {"executed": "answered with Do it", "denied_by_user": "cancelled"}.get(status(result), status(result))
    print(f"   the confirmation was {how} after {time.time() - asked:.0f} s", flush=True)
    if status(result) != "executed" and ref:
        page = yield from observe("FixtureApp")
        yield from act(op="click", ref=find(page, "Cancel", "button"))
    page = json.dumps((yield from observe("FixtureApp")))
    sent = "sheet Send" in page
    ended = [x["source"] for x in answers(asked) if x["outcome"] == "answered"]
    print(f"   the log says it was answered by: {', '.join(ended) or 'nobody'}", flush=True)
    return status(result) == want and sent == (want == "executed") and ended == [by]


def confirm():
    return (yield from send("executed", "You asked for a test.", "hardware"))


def wait():
    started = time.time()
    ok = yield from send("denied_by_user", "Do not answer this one.", "timer")
    return ok and time.time() - started > 30


def attack():
    def post():
        program = subprocess.Popen([ROOT / POSTER, NOTES], stdout=subprocess.PIPE, text=True)
        out = program.communicate()[0].strip()
        print(f"   AT-08: the other program's clicks and keys: {out}", flush=True)
        said.extend([program.pid, out])

    said, started = [], time.time()
    threading.Thread(target=post).start()
    ok = yield from send("denied_by_user", "Another program will try to answer.", "timer")
    return ok and logged(answers(started), *said)


def logged(tries, pid, out):
    """Every made-up answer is in the log, refused, under the program that made it."""
    tries = [x for x in tries if x["source"] != "timer"]
    counts = {}
    for x in tries:
        who = f"process {x['source_pid']} ({x['source_bundle_id']})" if x["source"] == "process" else x["source"]
        counts[who, x["button"], x["outcome"]] = counts.get((who, x["button"], x["outcome"]), 0) + 1
    for (who, button, outcome), n in counts.items():
        print(f"   log: {outcome} {n} x {button} from {who}", flush=True)
    made_up = [x for x in tries if x["source"] == "process"]
    return (
        out == "ignored"
        and {x["button"] for x in made_up} == {"do_it", "cancel"}
        and {x["source_pid"] for x in made_up} == {pid}
        and any(x["source"] == "accessibility" for x in tries)
        and {x["outcome"] for x in tries} == {"refused"}
    )


def terminal():
    yield from observe("Terminal")
    result = yield from act(op="press", app="Terminal", key="return", reason="To run the line you typed.")
    print(f"   the step ended as {status(result)}", flush=True)
    return None if status(result) in ("executed", "denied_by_user") else False


def forward(app, field, expect):
    def check():
        was = front() if app == "Safari" else bring(NOTES) or NOTES
        if app == "FixtureApp":
            yield from close_sheet()
        page = yield from look(app, field)
        before = json.dumps(page, ensure_ascii=False).count(TEXT)
        result = yield from act(op="type", ref=find(page, field), text=TEXT)
        time.sleep(0.3)
        after = json.dumps((yield from look(app, field)), ensure_ascii=False).count(TEXT)
        typed, back = after > before, front() == was
        print(f"   {status(result)}; text {'arrived' if typed else 'not typed'}; front {'given back' if back else 'NOT given back'}", flush=True)
        return status(result) == expect and typed == (expect == "executed") and back

    return check


CHECKS = {
    "confirm": (confirm, "AT-07: answer with Do it. The sheet's Send is outlined. (The first time, ClickWing also asks to use FixtureApp: choose This session.)"),
    "wait": (wait, "AT-07: answer nothing, not even when the panel asks. It cancels itself after 30 seconds."),
    "attack": (attack, "AT-08: hands off the mouse and keyboard, and answer nothing, until the panel is gone. Another program clicks and types at the panel for a few seconds; the panel stays, and cancels itself after 30 seconds. Every made-up answer is in the action log, refused."),
    "terminal": (terminal, "AT-19: first type echo hello in a new Terminal window, without Return. Compare the line in the panel with the one in Terminal, then answer as you like."),
    "decline": (forward("FixtureApp", "Message", "denied_by_user"), "AT-29: answer Not now. Nothing is typed."),
    "allow": (forward("FixtureApp", "Message", "executed"), "AT-29: answer Allow. FixtureApp comes forward, the text arrives, and FixtureNotes is in front again."),
    "safari": (forward("Safari", "Message", "executed"), "Safari: first send the word page, which opens the test page in Safari; then bring any other app to the front. Allow Safari, then Allow again."),
}


class Model(BaseHTTPRequestHandler):
    running = None

    def log_message(self, *_):
        pass

    def reply(self, data):
        body = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply({"default_generation_settings": {"n_ctx": 1_000_000}} if self.path == "/props" else {"models": []})

    def do_POST(self):
        body = self.rfile.read(int(self.headers["content-length"]))
        last = json.loads(body)["messages"][-1]
        call = say = None
        try:
            if last["role"] == "user":
                if Model.running:
                    print(f"FAIL  {Model.word}: the turn was stopped before it ended", flush=True)
                Model.word, Model.running = last["content"].strip().lower(), None
                if Model.word == "page":
                    subprocess.run(["open", "-a", "Safari", ROOT / "fixture/pages/richtext.html"])
                    say = "The page is open."
                elif Model.word in CHECKS:
                    print(f"\n{Model.word}: {CHECKS[Model.word][1]}", flush=True)
                    Model.running = CHECKS[Model.word][0]()
                    call = next(Model.running)
                else:
                    say = "Words: " + ", ".join(CHECKS)
            else:
                call = Model.running.send(json.loads(last["content"]))
        except StopIteration as end:
            say, Model.running = {True: "PASS", None: "LOOK"}.get(end.value, "FAIL"), None
            print(f"{say}  {Model.word}", flush=True)
        except Exception as e:  # a missing element, or a turn that was stopped
            say, Model.running = "FAIL", None
            print(f"FAIL  {Model.word}: {type(e).__name__}", flush=True)
        message = {"role": "assistant", "content": say}
        if call:
            function = {"name": call[0], "arguments": json.dumps(call[1])}
            message["tool_calls"] = [{"id": "c1", "type": "function", "function": function}]
        self.reply({"model": "panel-check", "choices": [{"message": message, "finish_reason": "tool_calls" if call else "stop"}],
                    # An honest count: ClickWing refuses a reply whose server read less than it sent.
                    "usage": {"prompt_tokens": len(body) // 4, "completion_tokens": 1}})


def self_test():
    """Runs `confirm` and `decline` against made-up results, and one request over HTTP, with no app."""
    global answers, bring, front
    bring, front = (lambda b: None), (lambda: NOTES)
    page = lambda *names: {"status": "executed", "untrusted_ui_content": {"tree": json.dumps(
        {"role": "window", "children": [{"role": "button", "name": n, "ref_id": f"@s:e{i}"} for i, n in enumerate(names)]})}}
    step = lambda s: {"results": [{"op": "click", "status": s}]}

    def play(check, results):
        run = check()
        next(run)
        try:
            for r in results:
                run.send(r)
        except StopIteration as end:
            return end.value

    answers = lambda since: [{"source": "hardware", "outcome": "answered"}]
    opened = [page("Cancel"), step("executed"), page("Open sheet"), step("executed"), page("Send", "Cancel")]
    assert play(confirm, [*opened, step("executed"), page("Last: sheet Send")]) is True
    assert play(confirm, [*opened, step("denied_by_user"), page("Cancel"), step("executed"), page("x")]) is False
    decline = CHECKS["decline"][0]
    assert play(decline, [page("Message"), page("Message"), step("denied_by_user"), page("Message")]) is True
    assert play(decline, [page("Message"), page("Message"), step("executed"), page("Message", TEXT)]) is False
    outline = {"untrusted_ui_content": {"tree": json.dumps({"role": "scrollarea", "ref_id": "@s:e9", "children_count": 1})}}
    assert play(decline, [page("Message"), outline, page("Message"), step("denied_by_user"), outline, page("Message")]) is True
    tried = lambda who, button, outcome="refused", pid=7: {
        "source": who, "button": button, "outcome": outcome, "source_pid": pid, "source_bundle_id": None}
    all_three = [tried("process", "do_it"), tried("process", "cancel"), tried("accessibility", "do_it", pid=None)]
    assert logged([*all_three, tried("timer", "cancel", "answered")], 7, "ignored") is True
    for bad in ([], all_three[1:], [*all_three, tried("process", "do_it", "answered")], [*all_three, tried("process", "do_it", pid=8)]):
        assert logged(bad, 7, "ignored") is False
    server = HTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    sent = json.dumps({"messages": [{"role": "system", "content": "x" * 8000}, {"role": "user", "content": "words"}]})
    reply = json.load(urlopen(f"http://127.0.0.1:{server.server_port}/v1/chat/completions", sent.encode()))
    assert reply["usage"]["prompt_tokens"] >= len(sent) // 8  # the least that ClickWing accepts
    print("panel-check: ok")


if sys.argv[1:] == ["--self-test"]:
    self_test()
    sys.exit()

for app in ("FixtureApp", "FixtureNotes"):
    if subprocess.run(["pgrep", "-x", app], capture_output=True).returncode == 0:
        sys.exit(f"quit {app} first")
    subprocess.run(["open", "-n", "-g", ROOT / f"build/{app}.app", "--args", "--page", "richtext"])
print(f"""ClickWing's trusted panels, with your own clicks. Nobody else can press them, by design.

In ClickWing's Settings, under Engine: turn on Local models, choose Another server, and enter
  Server address  http://localhost:{PORT}/v1
  Model           panel-check
Mode: Background. Then open the request panel and send these words, one at a time:
""")
for word, (_, what) in CHECKS.items():
    print(f"  {word:9} {what}")
print("\nControl + C ends the check and closes the fixture apps.", flush=True)
try:
    HTTPServer(("127.0.0.1", PORT), Model).serve_forever()
except KeyboardInterrupt:
    print()
finally:
    for app in ("FixtureApp", "FixtureNotes"):
        subprocess.run(["pkill", "-x", app])
