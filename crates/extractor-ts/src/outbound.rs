use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin, U},
    routes::Route,
};
use appintel_model::{Client, FactKey};
use serde_json::{Value, json};

fn template(file: &File, n: &N) -> Option<String> {
    match kind(unwrap(n)) {
        "Literal" => unwrap(n)["value"].as_str().map(str::to_owned),
        "TemplateLiteral" => file
            .text
            .get(start(unwrap(n)) + 1..end(unwrap(n)) - 1)
            .map(str::to_owned),
        _ => None,
    }
}
/// The text of a string literal or of a template without substitutions.
fn static_text(n: &N) -> Option<String> {
    let n = unwrap(n);
    match kind(n) {
        "Literal" => n["value"].as_str().map(str::to_owned),
        "TemplateLiteral" if items(&n["expressions"]).is_empty() => {
            n["quasis"][0]["value"]["cooked"]
                .as_str()
                .map(str::to_owned)
        }
        _ => None,
    }
}
fn method(obj: &N, default: &str) -> String {
    let v = field(obj, "method");
    if v.is_null() {
        default.into()
    } else {
        v["value"]
            .as_str()
            .map(str::to_uppercase)
            .unwrap_or_else(|| U.into())
    }
}
fn matches_path(path: &str, url: &str) -> bool {
    let trim = |s: &str| {
        s.trim_matches('/')
            .split('/')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let a = trim(path);
    let b = trim(url.split(['?', '#']).next().unwrap_or(url));
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, s)| p == &s || (p.starts_with(':') && !s.is_empty()))
}
/// Whether an axios options argument may set `baseURL`: an options object
/// that sets it, spreads another object or computes a key, or options that
/// are not an object literal. No options set none.
fn may_set_base_url(options: &N) -> bool {
    if options.is_null() {
        return false;
    }
    let options = unwrap(options);
    kind(options) != "ObjectExpression"
        || !field(options, "baseURL").is_null()
        || items(&options["properties"])
            .iter()
            .any(|p| kind(p) == "SpreadElement" || p["computed"] == true)
}
/// The options argument of an axios call `op` (`default` for `axios(...)`):
/// the first argument for `request` and a config-only call, the second for
/// `get`, `delete`, `head` and `options`, the third for `post`, `put` and
/// `patch`, whose second is the request body.
fn axios_options<'a>(op: &str, arguments: &'a N) -> &'a N {
    let first = &arguments[0];
    match op {
        "request" => first,
        "default" if kind(unwrap(first)) == "ObjectExpression" => first,
        "post" | "put" | "patch" => &arguments[2],
        _ => &arguments[1],
    }
}
/// `based`: a base URL the call does not show may prefix `url`, so a relative
/// `url` is not known to stay on the app's own origin.
fn attrs(g: &Graph, routes: &[Route], verb: &str, url: Option<String>, based: bool) -> N {
    let mut dest = json!(U);
    if let Some(s) = &url {
        if s.starts_with('/') && !s.starts_with("//") {
            let mut candidates = routes
                .iter()
                .filter(|r| (verb == r.method || r.method == "ALL") && matches_path(&r.path, s));
            if let Some(r) = candidates.next()
                && candidates.next().is_none()
            {
                dest = g.files[r.f].file.span(r.unit)
            }
        } else if (s.starts_with("https://") || s.starts_with("http://"))
            && !s.split('/').nth(2).unwrap_or("").contains("${")
        {
            dest = json!("external")
        }
    }
    let mut attrs =
        json!({"method":verb,"url_template":url.as_deref().unwrap_or(U),"target_route":dest});
    // Kept past redaction, unlike the template: the call stays on the app's own origin.
    if !based
        && url
            .as_deref()
            .is_some_and(|s| s.starts_with('/') && !s.starts_with("//"))
    {
        attrs["same_origin"] = json!(true);
    }
    if let Some((host, scheme)) = url.as_deref().and_then(destination) {
        attrs["external_host"] = json!(host);
        if let Some(scheme) = scheme {
            attrs["transport_scheme"] = json!(scheme);
        }
    }
    attrs
}
/// Read only the authority of a literal URL or a template with a static authority.
fn destination(url: &str) -> Option<(String, Option<String>)> {
    let (rest, scheme) = if let Some(rest) = url.strip_prefix("//") {
        (rest, None)
    } else {
        let (scheme, rest) = url.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https") {
            return None;
        }
        (rest, Some(scheme))
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains("${") || authority.contains('\\') {
        return None;
    }
    let authority = authority.rsplit('@').next()?;
    let (host, port) = if let Some(ip) = authority.strip_prefix('[') {
        let (ip, suffix) = ip.split_once(']')?;
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':')?)
        };
        (
            format!("[{}]", ip.parse::<std::net::Ipv6Addr>().ok()?),
            port,
        )
    } else {
        let (host, port) = authority
            .split_once(':')
            .map_or((authority, None), |(host, port)| (host, Some(port)));
        let host = host.trim_end_matches('.');
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        {
            return None;
        }
        (host.to_ascii_lowercase(), port)
    };
    if port.is_some_and(|port| port.parse::<u16>().is_err()) {
        return None;
    }
    Some((host, scheme))
}
fn rtk_base<'a>(g: &Graph<'a>, f: usize, call: &'a N) -> Option<(usize, &'a N)> {
    let ix = &g.files[f];
    let mut p = ix.parent(call);
    let mut builder = false;
    while let Some(n) = p {
        if kind(n) == "Property" && name(&n["key"]) == "endpoints" {
            let id = &n["value"]["params"][0];
            let receiver = &call["callee"]["object"];
            builder = kind(id) == "Identifier"
                && ix.file.bindings.get(&start(receiver)) == Some(&start(id));
        }
        if builder && kind(n) == "CallExpression" {
            let base = match g.value(f, &n["callee"]) {
                Origin::Ext(pkg, name)
                    if pkg.starts_with("@reduxjs/toolkit/query") && name == "createApi" =>
                {
                    Some((f, n))
                }
                Origin::Product {
                    pkg,
                    factory,
                    member,
                    file,
                    site,
                } if pkg.starts_with("@reduxjs/toolkit/query")
                    && factory == "createApi"
                    && member == "injectEndpoints" =>
                {
                    g.files[file].call_at(site).map(|x| (file, x))
                }
                _ => None,
            };
            if let Some((i, base)) = base {
                let v = field(&base["arguments"][0], "baseQuery");
                if let Origin::Product {
                    pkg,
                    factory,
                    file,
                    site,
                    ..
                } = g.value(i, v)
                    && pkg.starts_with("@reduxjs/toolkit/query")
                    && factory == "fetchBaseQuery"
                {
                    let init = g.files[file].call_at(site)?;
                    return Some((file, field(&init["arguments"][0], "baseUrl")));
                }
            }
        }
        p = ix.parent(n);
    }
    None
}
fn endpoints<'a>(n: &'a N, urls: &mut Vec<(&'a N, &'a N)>) {
    let n = unwrap(n);
    match kind(n) {
        "ArrowFunctionExpression" | "FunctionExpression" => endpoints(&n["body"], urls),
        "BlockStatement" => children(n, |s| endpoints(s, urls)),
        "ReturnStatement" => endpoints(&n["argument"], urls),
        "ObjectExpression" => {
            let url = field(n, "url");
            if !url.is_null() {
                urls.push((url, n))
            }
        }
        "Literal" | "TemplateLiteral" => urls.push((n, &N::Null)),
        _ => {}
    }
}
/// SDK call levels (#128 amendment): a client's construction, a call on the
/// client, or the client handed to other code.
const CONSTRUCTION: &str = "construction";
const DIRECT: &str = "direct";
const INDIRECT: &str = "indirect";

fn sdk(level: &str, data_transfer: bool) -> N {
    let mut attrs =
        json!({"target_route":"external","sdk_level":level,"data_transfer":data_transfer});
    if level == DIRECT {
        attrs["endpoint"] = json!(U);
    }
    attrs
}

/// Whether calling (or with `new`, constructing) `export` of `pkg` builds a
/// catalogue client: any constructed export, except that an AWS package's
/// client classes end in `Client` (its commands do not), and nodemailer's
/// `createTransport` factory.
fn constructs_client(g: &Graph, pkg: &str, export: &str, new: bool) -> bool {
    match g.provider(pkg) {
        Some("aws") => new && export.ends_with("Client"),
        Some("smtp") => new || export.ends_with("createTransport"),
        Some(_) => new,
        None => false,
    }
}

/// The constructor options position and the keys that can redirect a client.
/// These are package APIs, independent of a trusted catalogue's organisation IDs.
pub(crate) fn endpoint_options(package: &str) -> (usize, &[&str]) {
    match package {
        // https://github.com/openai/openai-node/blob/master/src/client.ts
        // AzureOpenAI: https://github.com/openai/openai-node/blob/master/src/azure.ts
        "openai" => (0, &["baseURL", "endpoint", "provider", "fetch"]),
        // https://github.com/anthropics/anthropic-sdk-typescript/blob/main/src/client.ts
        "@anthropic-ai/sdk" => (0, &["baseURL", "fetch"]),
        // https://registry.npmjs.org/@aws-sdk/client-s3/-/client-s3-3.1190.0.tgz
        // dist-es/endpoint/EndpointParameters.js, also checked in client-ses and client-dynamodb.
        // https://registry.npmjs.org/@smithy/core/-/core-3.43.0.tgz
        // dist-types/submodules/endpoints/middleware-endpoint/resolveEndpointConfig.d.ts
        p if p.starts_with("@aws-sdk/client-") => {
            (0, &["endpoint", "endpointProvider", "requestHandler"])
        }
        // https://registry.npmjs.org/nodemailer/-/nodemailer-10.6.7.tgz
        // smtp-connection/index.js and smtp-transport/index.js
        "nodemailer" => (
            0,
            &[
                "host",
                "url",
                "service",
                "SES",
                "sendmail",
                "streamTransport",
                "jsonTransport",
            ],
        ),
        // https://github.com/resend/resend-node/blob/main/src/resend.ts
        "resend" => (1, &["baseUrl"]),
        // https://github.com/stripe/stripe-node/blob/master/src/stripe.core.ts
        "stripe" => (1, &["host", "httpClient"]),
        // https://registry.npmjs.org/postmark/-/postmark-5.1.1.tgz
        // dist/client/models/client/HttpClient.js
        "postmark" => (1, &["requestHost"]),
        // https://registry.npmjs.org/@sentry/core/-/core-11.27.0.tgz
        // build/types/types/options.d.ts
        p if p.starts_with("@sentry/") => (0, &["dsn", "tunnel", "transport"]),
        // https://registry.npmjs.org/@sendgrid/mail/-/mail-8.1.6.tgz
        // src/classes/mail-service.js: setClient replaces its managed client.
        // No public mail-service constructor endpoint option.
        "@sendgrid/mail" => (0, &[]),
        // https://github.com/twilio/twilio-node/blob/main/src/base/BaseTwilio.ts
        "twilio" => (2, &["httpClient", "edge", "region"]),
        _ => (0, &[]),
    }
}

fn endpoint_host(name: &str, text: &str) -> N {
    let parsed = match name {
        "host" | "requestHost" if !text.contains(['/', '@', '?', '#']) => {
            destination(&format!("//{text}"))
        }
        "url" => text
            .strip_prefix("smtp:")
            .or_else(|| text.strip_prefix("smtps:"))
            .and_then(destination),
        "baseURL" | "baseUrl" | "endpoint" | "dsn" | "tunnel" => destination(text),
        _ => None,
    };
    parsed
        .and_then(|(host, _)| url::Host::parse(&host).ok())
        .map_or_else(|| json!(U), |host| json!({"host":host.to_string()}))
}

fn constructor_endpoint(package: &str, factory: &str, made: &N) -> N {
    let (index, names) = endpoint_options(package);
    let args = items(&made["arguments"]);
    let azure = package == "openai" && factory.split('.').next_back() == Some("AzureOpenAI");
    let known_factory = match package {
        "nodemailer" => factory.ends_with("createTransport"),
        // https://registry.npmjs.org/twilio/-/twilio-6.4.0.tgz (lib/index.js)
        "twilio" => matches!(factory, "" | "default" | "Twilio" | "default.Twilio"),
        "openai" => {
            kind(made) == "NewExpression"
                && (azure || matches!(factory, "" | "OpenAI" | "default" | "default.OpenAI"))
        }
        _ => kind(made) == "NewExpression",
    };
    if !known_factory
        || args.iter().any(|arg| kind(arg) == "SpreadElement")
        || args.len() > index + 1
    {
        return json!(U);
    }
    let default = if azure { U } else { "none" };
    let Some(options) = args.get(index).map(unwrap) else {
        return json!(default);
    };
    if package == "nodemailer"
        && let Some(url) = static_text(options)
    {
        return endpoint_host("url", &url);
    }
    if kind(options) != "ObjectExpression" {
        return json!(U);
    }
    let mut status = None;
    for p in items(&options["properties"]) {
        if names.is_empty()
            || name(&p["key"]) == "__proto__"
            || kind(p) != "Property"
            || p["computed"] == true
        {
            return json!(U);
        }
        let key = name(&p["key"]);
        if names.contains(&key) && !(package == "openai" && key == "endpoint" && !azure) {
            if status.is_some() {
                return json!(U);
            }
            status =
                Some(static_text(&p["value"]).map_or_else(|| json!(U), |v| endpoint_host(key, &v)));
        }
    }
    status.unwrap_or_else(|| json!(default))
}

/// Additional opaque options may change the destination. The OpenAI and Anthropic
/// request types also accept an absolute path or a default base URL:
/// https://github.com/openai/openai-node/blob/master/src/internal/request-options.ts
/// https://github.com/anthropics/anthropic-sdk-typescript/blob/main/src/internal/request-options.ts
pub(crate) fn request_override(package: &str, call: &N) -> bool {
    let (_, names) = endpoint_options(package);
    let method = prop(&call["callee"]);
    if matches!(package, "openai" | "@anthropic-ai/sdk")
        && matches!(method, "get" | "post" | "patch" | "put" | "delete")
        && !static_text(&call["arguments"][0])
            .is_some_and(|path| path.starts_with('/') && !path.starts_with("//"))
    {
        return true;
    }
    let redirect = |key: &str| {
        names.contains(&key)
            || (matches!(package, "openai" | "@anthropic-ai/sdk")
                && matches!(key, "defaultBaseURL" | "path"))
    };
    items(&call["arguments"])
        .iter()
        .enumerate()
        .any(|(index, arg)| {
            let arg = unwrap(arg);
            if kind(arg) == "SpreadElement" {
                return true;
            }
            if index == 0 {
                // Some methods take only request options. An explicit redirect
                // in this position cannot safely be assumed to be payload.
                return items(&arg["properties"])
                    .iter()
                    .any(|p| redirect(name(&p["key"])));
            }
            kind(arg) != "ObjectExpression"
                || items(&arg["properties"]).iter().any(|p| {
                    kind(p) != "Property" || p["computed"] == true || redirect(name(&p["key"]))
                })
        })
}

/// A direct SDK call transfers data when an argument is not a static value.
fn transfers(g: &Graph, f: usize, c: &N) -> bool {
    items(&c["arguments"]).iter().any(|a| !fixed(g, f, a))
}

/// A static value: a literal, a template without substitutions, `undefined`,
/// an object or array literal of static values, or a catalogue package's
/// request object (`new PutObjectCommand({...})`) built from static values.
fn fixed(g: &Graph, f: usize, n: &N) -> bool {
    let n = unwrap(n);
    match kind(n) {
        "Literal" => true,
        "TemplateLiteral" => items(&n["expressions"]).is_empty(),
        "Identifier" => name(n) == "undefined",
        "ObjectExpression" => items(&n["properties"])
            .iter()
            .all(|p| kind(p) == "Property" && p["computed"] != true && fixed(g, f, &p["value"])),
        "ArrayExpression" => items(&n["elements"])
            .iter()
            .all(|e| e.is_null() || fixed(g, f, e)),
        "NewExpression" => {
            matches!(g.value(f, &n["callee"]), Origin::Ext(pkg, _) if g.provider(&pkg).is_some())
                && items(&n["arguments"]).iter().all(|a| fixed(g, f, a))
        }
        _ => false,
    }
}

/// The catalogue clients in a call argument: the argument itself, or a
/// property value or element of an object or array literal, at any depth.
fn clients<'a>(g: &Graph<'a>, f: usize, n: &'a N, out: &mut Vec<(&'a N, String)>) {
    let n = unwrap(n);
    match kind(n) {
        "ObjectExpression" => {
            for p in items(&n["properties"]) {
                if kind(p) == "Property" {
                    clients(g, f, &p["value"], out)
                }
            }
        }
        "ArrayExpression" => {
            for e in items(&n["elements"]) {
                clients(g, f, e, out)
            }
        }
        "Identifier" | "MemberExpression" | "ThisExpression" => {
            if let Origin::Product {
                pkg,
                factory,
                member,
                file,
                site,
            } = g.value(f, n)
                && member.is_empty()
                && let Some(made) = g.files[file].call_at(site)
                && constructs_client(g, &pkg, &factory, kind(made) == "NewExpression")
            {
                out.push((n, pkg))
            }
        }
        _ => {}
    }
}

/// The name of the API a client is handed to.
fn receiver(g: &Graph, f: usize, callee: &N) -> String {
    let callee = unwrap(callee);
    match g.value(f, callee) {
        Origin::Ext(_, n) if !n.is_empty() => n.strip_prefix("default.").unwrap_or(&n).into(),
        _ => match kind(callee) {
            "Identifier" => name(callee).into(),
            "MemberExpression" if !prop(callee).is_empty() => prop(callee).into(),
            _ => U.into(),
        },
    }
}
pub fn outbound<'a>(g: &Graph<'a>, f: usize, c: &'a N, routes: &[Route], out: &mut Sink) {
    let ix = &g.files[f];
    let callee = &c["callee"];
    let first = &c["arguments"][0];
    let o = g.value(f, callee);
    let emit = |out: &mut Sink, unit: &N, client: Client, pkg: &str, op: &str, attrs: N| {
        let Value::Object(attrs) = attrs else { return };
        out.fact(
            ix,
            unit,
            FactKey::OutboundCall {
                client,
                package: pkg.into(),
                operation: op.into(),
            },
            attrs,
        )
    };
    match o {
        Origin::Global(n)
            if matches!(n.as_str(), "fetch" | "globalThis.fetch" | "window.fetch") =>
        {
            emit(
                out,
                callee,
                Client::Fetch,
                "",
                "",
                attrs(
                    g,
                    routes,
                    &method(&c["arguments"][1], "GET"),
                    template(ix.file, first),
                    false,
                ),
            )
        }
        Origin::Ext(ref pkg, ref n) if pkg == "axios" => {
            let op = n.strip_prefix("default.").unwrap_or(n);
            if matches!(
                op,
                "default"
                    | "request"
                    | "get"
                    | "put"
                    | "delete"
                    | "patch"
                    | "head"
                    | "post"
                    | "options"
            ) {
                let (url, verb) = if matches!(op, "default" | "request") {
                    (
                        if kind(first) == "ObjectExpression" {
                            field(first, "url")
                        } else {
                            first
                        },
                        method(first, "GET"),
                    )
                } else {
                    (first, op.to_uppercase())
                };
                emit(
                    out,
                    callee,
                    Client::Axios,
                    "axios",
                    if op == "default" { "" } else { op },
                    attrs(
                        g,
                        routes,
                        &verb,
                        template(ix.file, url),
                        g.axios_default_base
                            || may_set_base_url(axios_options(op, &c["arguments"])),
                    ),
                )
            }
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            file,
            site,
        } if pkg == "axios"
            && factory.ends_with("create")
            && matches!(
                member.as_str(),
                "request" | "get" | "put" | "delete" | "patch" | "head" | "post" | "options"
            ) =>
        {
            let (url, verb) = if member == "request" {
                (field(first, "url"), method(first, "GET"))
            } else {
                (first, member.to_uppercase())
            };
            // The instance's own options, when its `create` call is found;
            // the global defaults it inherits; the call's options.
            let based = g.files[file]
                .call_at(site)
                .is_none_or(|made| may_set_base_url(&made["arguments"][0]))
                || g.axios_default_base
                || may_set_base_url(axios_options(member, &c["arguments"]));
            emit(
                out,
                callee,
                Client::Axios,
                "axios",
                member,
                attrs(g, routes, &verb, template(ix.file, url), based),
            )
        }
        Origin::Ext(ref pkg, ref n) if constructs_client(g, pkg, n, kind(c) == "NewExpression") => {
            // A construction is recorded (as `new`, as E2 arm X labels it),
            // labelled so it never reads as usage or data transfer.
            let op = if kind(c) == "NewExpression" {
                "new"
            } else {
                n.strip_prefix("default.").unwrap_or(n)
            };
            emit(out, callee, Client::Sdk, pkg, op, sdk(CONSTRUCTION, false));
            // A region setting in the constructor's options: a static literal
            // is the region, anything else is `unresolved` (#151).
            let region = field(first, "region");
            if !region.is_null() {
                let region = static_text(region)
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| U.to_owned());
                out.fact(
                    ix,
                    field(first, "region"),
                    FactKey::ClientRegion {
                        package: pkg.as_str().into(),
                        region: region.as_str().into(),
                    },
                    crate::attr_map([(
                        "endpoint",
                        if g.changed_endpoints.contains(&(f, c as *const N as usize))
                            || g.redirected_requests.contains(&(f, c as *const N as usize))
                        {
                            json!(U)
                        } else {
                            constructor_endpoint(pkg, n, c)
                        },
                    )]),
                )
            }
        }
        Origin::Ext(ref pkg, ref n)
            if (g.provider(pkg) == Some("sentry")
                && matches!(
                    n.as_str(),
                    "captureException" | "captureMessage" | "captureEvent" | "captureFeedback"
                ))
                || (g.provider(pkg) == Some("sendgrid") && n.ends_with(".send")) =>
        {
            emit(
                out,
                callee,
                Client::Sdk,
                pkg,
                n.strip_prefix("default.").unwrap_or(n),
                sdk(DIRECT, transfers(g, f, c)),
            )
        }
        Origin::Product {
            ref pkg,
            ref member,
            ..
        } if matches!(pkg.as_str(), "openai" | "@anthropic-ai/sdk") && member == "withOptions" => {
            emit(
                out,
                &callee["property"],
                Client::Sdk,
                pkg,
                member,
                sdk(CONSTRUCTION, false),
            );
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            file,
            site,
        } if !member.is_empty()
            && match g.provider(pkg) {
                Some("aws") => member == "send",
                Some("smtp") => factory.ends_with("createTransport") && member == "sendMail",
                Some("sentry") => matches!(
                    member.as_str(),
                    "captureException" | "captureMessage" | "captureEvent" | "captureFeedback"
                ),
                None => false,
                Some(_) => true,
            } =>
        {
            let mut attrs = sdk(DIRECT, transfers(g, f, c));
            if !g.changed_endpoints.contains(&(file, site))
                && !request_override(pkg, c)
                && let Some(made) = g.files[file].call_at(site)
            {
                attrs["endpoint"] = constructor_endpoint(pkg, factory, made);
            }
            if attrs["data_transfer"] == true
                && let Some(host) = attrs["endpoint"]["host"].as_str()
            {
                attrs["external_host"] = json!(host);
            }
            emit(
                out,
                if kind(callee) == "MemberExpression" {
                    &callee["property"]
                } else {
                    callee
                },
                Client::Sdk,
                pkg,
                member,
                attrs,
            )
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            ..
        } if pkg.starts_with("@trpc/")
            && matches!(
                factory.as_str(),
                "createTRPCClient" | "createTRPCProxyClient" | "createTRPCReact" | "createTRPCNext"
            )
            && member.contains('.')
            && matches!(
                prop(callee),
                "useQuery"
                    | "useMutation"
                    | "useInfiniteQuery"
                    | "useSuspenseQuery"
                    | "query"
                    | "mutate"
                    | "subscribe"
            ) =>
        {
            emit(
                out,
                &callee["object"],
                Client::Fetch,
                "@trpc/client",
                "trpc",
                json!({"target_route":U,"method":U,"url_template":U}),
            )
        }
        Origin::Unknown
            if matches!(prop(callee), "sendMail")
                || (prop(callee) == "create"
                    && prop(&callee["object"]) == "sessions"
                    && prop(&callee["object"]["object"]) == "checkout")
                || (prop(callee) == "send" && prop(&callee["object"]) == "emails") =>
        {
            let op = match prop(callee) {
                "create" => "checkout.sessions.create",
                "send" => "emails.send",
                other => other,
            };
            let mut attrs = sdk(DIRECT, transfers(g, f, c));
            attrs["target_route"] = json!(U);
            emit(out, callee, Client::Sdk, U, op, attrs)
        }
        _ => {}
    }
    // A catalogue client handed to other code: an argument, or a property
    // value inside an object literal argument, that is the client itself.
    let mut handed = vec![];
    for argument in items(&c["arguments"]) {
        clients(g, f, argument, &mut handed);
    }
    for (unit, pkg) in handed {
        emit(
            out,
            unit,
            Client::Sdk,
            &pkg,
            &receiver(g, f, callee),
            sdk(INDIRECT, false),
        )
    }
    if matches!(prop(callee), "query" | "mutation" | "infiniteQuery")
        && let Some((i, base)) = rtk_base(g, f, c)
    {
        let query = field(first, "query");
        let mut urls = vec![];
        endpoints(query, &mut urls);
        // A base URL that is not written out may point anywhere.
        let based = !base.is_null() && template(g.files[i].file, base).is_none();
        for (url, obj) in urls {
            let url_text = template(ix.file, url).map(|u| {
                if u.contains("://") {
                    return u;
                }
                if !base.is_null()
                    && let Some(s) = template(g.files[i].file, base)
                {
                    format!("{}/{}", s.trim_end_matches('/'), u.trim_start_matches('/'))
                } else {
                    u
                }
            });
            emit(
                out,
                url,
                Client::Fetch,
                "@reduxjs/toolkit",
                "rtk-query",
                attrs(g, routes, &method(obj, "GET"), url_text, based),
            );
        }
    }
}
