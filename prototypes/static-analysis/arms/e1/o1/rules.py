"""Generate a local Opengrep JSON ruleset (YAML-compatible) from the frozen catalogue."""
import json
from pathlib import Path

CATALOGUE = Path(__file__).resolve().parents[3] / "methods/e1/transformations.json"
DEPTH = -1


def pat(code):
    return {"pattern": code}


def focus(pattern, var):
    return {"patterns": [pat(pattern), {"focus-metavariable": var}]}


def sanitisers():
    output = []
    for api, spec in json.loads(CATALOGUE.read_text()).items():
        if api in ("bcryptjs.hash", "uuid.v5", "sanitize-html.default"):
            package, member = api.split(".")
            args = "$VALUE, $NAMESPACE" if spec.get("arity") == [2] else "$VALUE, ..."
            if member == "default":
                forms = [(f'import $F from "{package}"', "$F"),
                         (f'const $F = require("{package}")', "$F")]
            else:
                forms = [(f'import $LIB from "{package}"', f"$LIB.{member}"),
                         (f'import * as $LIB from "{package}"', f"$LIB.{member}"),
                         (f'const $LIB = require("{package}")', f"$LIB.{member}"),
                         (f'import {{ {member} as $F }} from "{package}"', "$F"),
                         (f'import {{ {member} }} from "{package}"', member)]
            for binding, callee in forms:
                local = callee.split(".")[0]
                exclusions = [{"pattern-not-inside": code} for code in (
                    "{ ...; const " + local + " = $OTHER; ...; }",
                    "function $FN(..., " + local + ", ...) { ... }",
                    "(..., " + local + ", ...) => $BODY",
                    "class $CLASS { ... $METHOD(..., " + local + ", ...) { ... } ... }",
                    "try { ... } catch (" + local + ") { ... }",

                )]
                output.append({"patterns": [{"pattern-inside": binding + "; ..."},
                                            pat(f"{callee}({args})"), *exclusions,
                                            {"focus-metavariable": "$VALUE"}], "exact": True})
        elif api == "SubtleCrypto.prototype.encrypt":
            for base in ("globalThis.crypto.subtle", "window.crypto.subtle"):
                output.append(dict(focus(base + ".encrypt($ALG, $KEY, $VALUE)", "$VALUE"), exact=True))
        elif spec.get("guard") == "prefix_bound":
            member = api.rsplit(".", 1)[1]
            # Require a statically typed string and a finite integer literal upper bound.
            output.append({"patterns": [pat(f"$S.{member}(0, $END)"),
                                        {"metavariable-type": {"metavariable": "$S", "type": "string"}},
                                        {"metavariable-regex": {"metavariable": "$END",
                                                                "regex": "^-?[0-9]{1,15}$"}},
                                        {"focus-metavariable": "$S"}],
                           "exact": True})
        else:
            raise ValueError("unimplemented catalogue entry " + api)
    return output


def rules():
    sources = [pat(s) for s in (
        "await $R.json()", "$R.body", "$R.body.$K", "$R.params.$K", "$R.query.$K",
        "$R.nextUrl.searchParams.get(...)", "$R.headers.get(...)", "$SESSION.user.id",
        "$SESSION.user.email", "$CTX.session.user", "process.env.$K",
    )]
    validated = {"patterns": [{"pattern-inside": "const $P = $Z.safeParse(...); ..."}, pat("$P.data")]}
    sources += [validated,
        {"patterns": [{"pattern-inside": "const $F = await $R.formData(); ..."},
                      pat("$F.get(...)")]},
        focus("<$TAG ... $PROP={$V} ... />", "$V"),
        focus('<input ... name=$NAME ... />', "$NAME"),
        focus("({..., events: {..., async createUser($EVENT) { ... }, ...}, ...})", "$EVENT"),
        focus("$P.mutation(async ($ARG) => { ... })", "$ARG"),
        focus("$P.query(async ($ARG) => { ... })", "$ARG"),
    ]
    actions = [focus("async function $FN(..., $P, ...) { 'use server'; ... }", "$P")]
    for sig in ("export async function $FN(..., $P, ...) { ... }",
                "export const $FN = async (..., $P, ...) => { ... }"):
        actions.append({"patterns": [{"pattern-inside": "'use server'; ..."}, pat(sig),
                                     {"focus-metavariable": "$P"}]})
    sources += actions
    # Whole arguments can hide their nested property sinks in the engine's
    # deduplication. Preserve the JSON wire representation as a separate rule.
    sinks = {
        "action-parameter": actions,
        "property": [focus("$F(..., {..., $KEY: $V, ...}, ...)", "$V"),
                     focus("$F(..., {..., $V, ...}, ...)", "$V")],
        "argument": [focus("$F(..., $ARG, ...)", "$ARG")],
    }
    def taint_rule(kind, inputs, endpoints):
        return {"id": "o1-" + kind, "mode": "taint", "languages": ["typescript", "javascript"],
                "severity": "INFO", "message": "Framework input reaches " + kind,
                "options": {"taint_interfile": True}, "pattern-sources": [dict(s, exact=True) for s in inputs],
                "pattern-sanitizers": sanitisers(), "pattern-sinks": endpoints}

    result = [taint_rule(kind, sources, endpoints) for kind, endpoints in sinks.items()]
    wire = [focus("JSON.stringify({..., $KEY: $V, ...})", "$V"),
            focus("JSON.stringify({..., $V, ...})", "$V")]
    result.append(taint_rule("validated-wire", [validated], wire))
    # User fields supplied to mail, payment and log APIs can also come from a
    # local service result or handler parameter with an application-defined type.
    sdk = ["$LIB.customers.create", "$LIB.emails.send", "$LIB.sendMail", "console.log", "console.error"]
    endpoints = [focus(f"{fn}(..., {{..., $KEY: $V, ...}}, ...)", "$V") for fn in sdk]
    result.append(taint_rule("sdk-field", [pat("$USER.email")], endpoints))
    return {"rules": result}


if __name__ == "__main__":
    print(json.dumps(rules(), indent=2))
