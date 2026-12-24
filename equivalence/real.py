#!/usr/bin/env python3
"""The same comparison for the Sieve applier against a throwaway Stalwart server: each program gets a fresh server
with the same accounts and scripts; outputs and the scripts left behind are compared.
CML_TEST_STALWART=<server> CML_TEST_STALWART_CLI=<stalwart-cli> python3 equivalence/real.py"""

import json
import os
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
from fake import ADMIN, Compare, Stalwart, certificate, engines  # noqa: E402

compare = Compare(os.path.dirname(here))
tmp = compare.tmp
ca = certificate(tmp, "ca")
USING = ("urn:ietf:params:jmap:core", "urn:stalwart:jmap", "urn:ietf:params:jmap:sieve", "urn:ietf:params:jmap:blob")
RULE = os.path.join(compare.repo, "rules", "plusaddress-autofolder.sieve")
OWN = 'require ["envelope"];\r\nif envelope :is "to" "boss@example.test" { redirect "boss+x@example.test"; }\r\n'
open(os.path.join(tmp, "own.sieve"), "w", newline="").write(OWN)
json.dump({"boss": {"file": "own.sieve", "name": "own-rule"}, "handmade": {"file": "own.sieve", "name": "plusaddress-hand"}}, open(os.path.join(tmp, "own.json"), "w"))
# account -> (script name, text, active)
SCRIPTS = {
    "fresh": [],
    "mine": [("my-own", "keep;", True)],
    "boss": [("my-old", "keep;", True)],
    "legacy": [("plusaddress-autofolder", 'require ["fileinto", "subaddress", "variables", "mailbox"];\r\n\r\nif address :detail :matches "to" "*" {\r\n    fileinto :create "${1}";\r\n}\r\n', True)],
    "idle": [("x", "keep;", False)],
    "team": [],
}
LINES = [{"@type": "create", "object": "Account", "value": {n: {"@type": "Group" if n == "team" else "User", "name": n, "domainId": "#dom"}}} for n in [*SCRIPTS, "handmade", "stale"]]


def prepare(mail, scripts):
    ids = {a["name"]: a["id"] for a in mail.call("x:Account/get", {"ids": None})["list"]}
    for account, listed in scripts.items():
        for name, text, active in listed:
            body = json.dumps({"using": list(USING), "methodCalls": [
                ["Blob/upload", {"accountId": ids[account], "create": {"b": {"data": [{"data:asText": text}]}}}, "0"],
                ["SieveScript/set", {"accountId": ids[account], "create": {"s": {"name": name, "blobId": "#b"}}, **({"onSuccessActivateScript": "#s"} if active else {})}, "1"]]}).encode()
            answer = mail.post(body)
            assert "s" in (answer[1][1].get("created") or {}), answer
    return ids


def left(mail, ids):
    out = {}
    for account, aid in sorted(ids.items()):
        found = mail.call("SieveScript/get", {"accountId": aid, "ids": None}, USING)["list"]
        texts = []
        for s in found:
            blob = mail.call("Blob/get", {"accountId": aid, "ids": [s["blobId"]], "properties": ["data:asText"]}, USING)["list"][0]
            texts.append((s["name"], bool(s["isActive"]), blob.get("data:asText")))
        out[account] = sorted(texts)
    return out


for number, (server, cli, label) in enumerate(engines()):
    for case, env_more, accounts in (("apply, then again", {}, None), ("dry run", {"SIEVE_APPLY_DRY_RUN": "1"}, None)):
        seen = {}
        for which, command in compare.programs("cmlf-sieve-apply").items():
            mail = Stalwart(server, cli, os.path.join(tmp, f"{number}-{which}-{case[:3]}"), lines=LINES)
            ids = prepare(mail, accounts or SCRIPTS)
            env = {"STALWART_URL": mail.url, "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "SIEVE_FILE": RULE, "SIEVE_OWN_FILE": tmp + "/own.json", "SIEVE_OWN_DIR": tmp, **env_more}
            seen[which] = ([compare.run(command, env), compare.run(command, env)], left(mail, ids))
            mail.stop()
        problems = []
        if seen["python"] != seen["rust"]:
            problems.append(f"python {seen['python']}\n      rust   {seen['rust']}")
        print("      " + seen["python"][0][0][1].strip().replace("\n", "\n      ") + seen["python"][0][0][2])
        compare.report(f"{label}: {case}", problems)
    # Intended difference: a declared script in which a filter was added in the web mail. The text has the form the web
    # mail writes: its header, its require, its rule, then the script it found. The Python program stops at this account.
    webmail = ('/* @metadata:begin\n{"version":1,"rules":[{"id":"r1","name":"Invoices","enabled":true,"matchType":"all","conditions":[{"field":"subject","comparator":"contains","value":"invoice"}],"actions":[{"type":"move","value":"Taxes"}],"stopProcessing":true}]}\n@metadata:end */\n\n'
               'require ["envelope", "fileinto", "mailbox"];\n\n# Rule: Invoices\nif header :contains "Subject" "invoice" {\n    fileinto "Taxes";\n    stop;\n}\n\n# --- External rules (managed outside Bulwark) ---\n'
               'if envelope :is "to" "boss@example.test" { redirect "boss+x@example.test"; }\r\n')
    seen = {}
    for which, command in compare.programs("cmlf-sieve-apply").items():
        mail = Stalwart(server, cli, os.path.join(tmp, f"{number}-{which}-web"), lines=LINES)
        ids = prepare(mail, {"handmade": [("plusaddress-hand", webmail, True)], "stale": []})
        env = {"STALWART_URL": mail.url, "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "SIEVE_FILE": RULE, "SIEVE_OWN_FILE": tmp + "/own.json", "SIEVE_OWN_DIR": tmp}
        first = compare.run(command, env)
        after = left(mail, ids)["handmade"]
        second = compare.run(command, env)
        seen[which] = (first, second, after, left(mail, ids)["handmade"], left(mail, ids)["team"])
        mail.stop()
    python, rust = seen["python"], seen["rust"]
    problems = []
    if python[0][0] != 1 or "refusing to destroy it" not in python[0][2]:
        problems.append(f"python: {python}")
    kept = [("plusaddress-hand", True, webmail)]
    for run in rust[:2]:
        if run[0] != 1 or "differs: User handmade" not in run[1] or "1 of them without the declared script" not in run[2]:
            problems.append(f"rust: {run}")
    if rust[2] != kept or rust[3] != kept or not rust[4]:
        problems.append(f"rust: the script is not as it was, or another account was not served: {rust[2:]}")
    print("      " + rust[0][1].strip().replace("\n", "\n      ") + "\n      " + rust[0][2].strip())
    compare.report(f"{label}: a filter added in the web mail to the declared script", problems)
    for what, text in (("of ours", "# plusaddress-autofolder: declared v0\r\nkeep;"), ("somebody wrote", "keep;")):
        seen = {}
        for which, command in compare.programs("cmlf-sieve-apply").items():
            mail = Stalwart(server, cli, os.path.join(tmp, f"{number}-{which}-{what[:3]}"), lines=LINES)
            ids = prepare(mail, {"stale": [("plusaddress-autofolder", text, False)]})
            env = {"STALWART_URL": mail.url, "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "SIEVE_FILE": RULE, "SIEVE_OWN_FILE": tmp + "/own.json", "SIEVE_OWN_DIR": tmp}
            seen[which] = (compare.run(command, env), left(mail, ids)["stale"], left(mail, ids)["team"])
            mail.stop()
        python, rust = seen["python"], seen["rust"]
        problems = []
        # Intended difference: the Python program stops at this account and the accounts after it get nothing.
        if python[0][0] != 1 or "alreadyExists" not in python[0][2] or python[2]:
            problems.append(f"python: {python}")
        if rust[0][0] != (what == "somebody wrote") or not rust[2]:
            problems.append(f"rust: {rust}")
        if what == "of ours" and [s[1] for s in rust[1]] != [True]:
            problems.append(f"rust, ours not replaced: {rust}")
        if what == "somebody wrote" and rust[1] != [("plusaddress-autofolder", False, text)]:
            problems.append(f"rust, text not kept: {rust}")
        compare.report(f"{label}: inactive script {what} under the name", problems)
compare.finish()
