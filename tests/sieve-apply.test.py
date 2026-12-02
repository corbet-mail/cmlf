#!/usr/bin/env python3
"""Self-test of cmlf-sieve-apply against a stub of Stalwart's JMAP answers (invented accounts). Run: python3 -I tests/sieve-apply.test.py
Proves: an account without a script gets the plus-address rule; an account with the declared text or with a script of its own text is untouched (named as differing);
the account declared in sieve-own.json takes over: its script of other text is deactivated, not deleted, and its name is printed; a second run changes nothing."""
import importlib.machinery
import importlib.util
import io
import json
import os
import sys
import tempfile
from contextlib import redirect_stdout

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
os.environ.setdefault("STALWART_URL", "https://stalwart.example.invalid:8443")
path = os.path.join(here, "..", "tools", "cmlf-sieve-apply")
spec = importlib.util.spec_from_loader("sieve_apply", importlib.machinery.SourceFileLoader("sieve_apply", path))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
fails = 0


def check(what, ok, detail=""):
    global fails
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails += 1
        print("      " + str(detail))


PLUS = 'require ["fileinto"];\nfileinto "x";\n'
OWN = 'require ["redirect"];\nredirect "a@example.invalid";\n' + PLUS
tmp = tempfile.mkdtemp()
open(os.path.join(tmp, "own.sieve"), "w").write(OWN)
open(os.path.join(tmp, "own.json"), "w").write(json.dumps({"_comment": "x", "boss": {"file": "own.sieve", "name": "own-rule"}, "boss2": {"file": "own.sieve", "name": "plusaddress-other"}, "adm": {"file": "own.sieve", "name": "plusaddress-admin"}}))
m.OWN_FILE, m.OWN_DIR = os.path.join(tmp, "own.json"), tmp
os.environ["STALWART_RECOVERY_ADMIN"] = "x:y"
os.environ["SIEVE_TEXT"] = PLUS.replace("fileinto \"x\"", ":detail fileinto \"x\"")
PLUS = os.environ["SIEVE_TEXT"]


class Server:
    def __init__(self):
        self.acc = [{"id": f"i{n}", "@type": "User", "name": n} for n in ("fresh", "plain", "mine", "boss", "boss2", "adm")]
        self.scripts = {"i" + n: [] for n in ("fresh", "plain", "mine", "boss", "boss2", "adm")}
        self.blobs = {}
        self.add("iplain", "plusaddress-autofolder", PLUS, True)
        self.add("imine", "my-own", "keep;", True)
        self.add("iboss", "plusaddress-autofolder-v2", "# old custom\nkeep;", True)
        self.add("iboss2", "plusaddress-other", OWN, True)
        self.add("iadm", "plusaddress-autofolder", "# hand written\nkeep;", True)
        self.sets = 0

    def add(self, aid, name, text, active):
        bid = f"b{len(self.blobs)}"
        self.blobs[bid] = text
        self.scripts[aid].append({"id": f"s{bid}", "name": name, "blobId": bid, "isActive": active})

    def __call__(self, admin, calls):
        out = []
        for meth, a, _ in calls:
            if meth == "x:Account/get":
                out.append({"list": self.acc})
            elif meth == "SieveScript/get":
                out.append({"list": [dict(s) for s in self.scripts[a["accountId"]]]})
            elif meth == "Blob/get":
                out.append({"list": [{"data:asText": self.blobs[a["ids"][0]]}]})
            elif meth == "Blob/upload":
                self.pending = a["create"]["b"]["data"][0]["data:asText"]
                out.append({})
            elif meth == "SieveScript/set":
                self.sets += 1
                aid = a["accountId"]
                for s in self.scripts[aid]:
                    s["isActive"] = False
                self.scripts[aid] = [s for s in self.scripts[aid] if s["id"] not in a.get("destroy", [])]
                self.add(aid, a["create"]["s"]["name"], self.pending, True)
                out.append({"created": {"s": {"id": "new"}}})
        return out


def run(srv):
    m.call = srv
    buf = io.StringIO()
    with redirect_stdout(buf):
        m.main()
    return buf.getvalue()


s = Server()
o = run(s)
act = lambda aid: [x["name"] for x in s.scripts[aid] if x["isActive"]]
check("fresh account gets the plus rule", act("ifresh") == ["plusaddress-autofolder"], o)
check("declared text untouched", act("iplain") == ["plusaddress-autofolder"])
check("own script of another account left alone and named", act("imine") == ["my-own"] and "differs" in o and "my-own" in o, o)
check("declared account: take-over, new script active", act("iboss") == ["own-rule"], o)
check("previous script kept inactive, not deleted", any(x["name"] == "plusaddress-autofolder-v2" and not x["isActive"] for x in s.scripts["iboss"]), s.scripts["iboss"])
check("previous name printed", "taking over" in o and "plusaddress-autofolder-v2" in o, o)
check("account already on the declared text untouched", act("iboss2") == ["plusaddress-other"])
check("admin case: the active script has the STANDARD name with other text: taken over by the declared other name", act("iadm") == ["plusaddress-admin"], s.scripts["iadm"])
check("admin case: the old `plusaddress-autofolder` is kept inactive", any(x["name"] == "plusaddress-autofolder" and not x["isActive"] and s.blobs[x["blobId"]].startswith("# hand written") for x in s.scripts["iadm"]), s.scripts["iadm"])
n = s.sets
o2 = run(s)
check("second run changes nothing", s.sets == n and "taking over" not in o2, o2)
if fails:
    print(f"{fails} self-test(s) failed", file=sys.stderr)
    sys.exit(1)
print("all self-tests passed")
