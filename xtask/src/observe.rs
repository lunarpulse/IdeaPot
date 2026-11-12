//! `cargo xtask observe` — read-only Grafana/Tempo/Loki/Prometheus queries so
//! agents can verify journeys without a browser. Prints metadata only (span
//! names, labels, log lines); never mutates Grafana.
//!
//! `GRAFANA_TOKEN_FILE` (path to a Grafana service-account token) sends
//! `Authorization: Bearer` on every request; unset or empty = anonymous (the
//! local compose fixture). Strict `verify` is scoped to one server process by
//! its `service.instance.id` (`--instance`).

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::StatusCode;
use serde_json::Value;

const DEFAULT_GRAFANA_URL: &str = "http://localhost:3000";
const TOKEN_FILE_ENV: &str = "GRAFANA_TOKEN_FILE";
const DEFAULT_SERVICE: &str = "ideapot-server";
const LOG_LIMIT: u32 = 50;
const SPAN_LIMIT: u32 = 100;
const DEFAULT_SINCE_SECONDS: u64 = 900;
/// How long `verify` keeps polling checks that are not yet visible: the
/// server's periodic metric reader exports every 60 s (SDK default) and
/// Tempo's TraceQL search trails ingestion, so a journey that just finished
/// may not be queryable yet.
const VERIFY_WAIT: Duration = Duration::from_secs(75);
const VERIFY_POLL: Duration = Duration::from_secs(5);
/// Spans emitted by 10.2 instrumentation that one journey must produce.
pub const EXPECTED_SPANS: [&str; 4] = [
    "http.request",
    "command",
    "sse.connection",
    "acquire_command_guard",
];
const COMMANDS_METRIC: &str = "commands_total";
const PROVIDER_METRIC: &str = "provider_requests_total";
/// One read-only request per datasource UID through Grafana's datasource
/// proxy, which needs only query access (a Viewer token), unlike listing
/// `/api/datasources`.
const DATASOURCE_PROBES: [(&str, &str); 3] = [
    ("tempo", "/api/status/buildinfo"),
    ("loki", "/loki/api/v1/status/buildinfo"),
    ("prometheus", "/api/v1/status/buildinfo"),
];

#[derive(Debug, PartialEq, Eq)]
pub enum ObserveCmd {
    Spans {
        service: String,
    },
    Logs {
        service: String,
        grep: Option<String>,
    },
    Metrics {
        query: String,
    },
    Verify {
        service: String,
        instance: String,
        with_provider: bool,
        since_seconds: u64,
    },
}

pub fn usage() -> &'static str {
    "usage: cargo xtask observe <spans [--service S] | logs [--service S] [--grep TEXT] | metrics --query PROMQL | verify --instance SERVICE_INSTANCE_ID [--service S] [--with-provider] [--since-seconds N (default 900; spans only)]>  (GRAFANA_URL, default http://localhost:3000; GRAFANA_TOKEN_FILE, unset = anonymous)"
}

pub fn parse(args: &[String]) -> Result<ObserveCmd, String> {
    let (sub, rest) = args.split_first().ok_or("missing observe subcommand")?;
    let mut service = DEFAULT_SERVICE.to_string();
    let mut instance = None;
    let mut grep = None;
    let mut query = None;
    let mut with_provider = false;
    let mut since_seconds = DEFAULT_SINCE_SECONDS;
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag.as_str() {
            "--service" => service = value("--service")?,
            "--grep" if sub == "logs" => grep = Some(value("--grep")?),
            "--query" if sub == "metrics" => query = Some(value("--query")?),
            "--instance" if sub == "verify" => instance = Some(value("--instance")?),
            "--with-provider" if sub == "verify" => with_provider = true,
            "--since-seconds" if sub == "verify" => {
                since_seconds = value("--since-seconds")?
                    .parse()
                    .map_err(|_| "--since-seconds needs a non-negative integer".to_string())?
            }
            other => return Err(format!("unexpected argument '{other}' for observe {sub}")),
        }
    }
    match sub.as_str() {
        "spans" => Ok(ObserveCmd::Spans { service }),
        "logs" => Ok(ObserveCmd::Logs { service, grep }),
        "metrics" => Ok(ObserveCmd::Metrics {
            query: query.ok_or("observe metrics needs --query")?,
        }),
        // Strict verification is one server process; there is no unscoped mode.
        "verify" => Ok(ObserveCmd::Verify {
            service,
            instance: instance.filter(|id| !id.trim().is_empty()).ok_or(
                "observe verify needs --instance <service.instance.id>; copy it from the server's startup line 'observability initialized ... service.instance.id=...'",
            )?,
            with_provider,
            since_seconds,
        }),
        other => Err(format!("unknown observe subcommand '{other}'")),
    }
}

pub fn cmd_observe(args: &[String]) -> i32 {
    let cmd = match parse(args) {
        Ok(cmd) => cmd,
        Err(error) => {
            eprintln!("observe: {error}");
            eprintln!("{}", usage());
            return 1;
        }
    };
    // A configured token file must work before any request is sent.
    let token = match token_from_env() {
        Ok(token) => token,
        Err(error) => {
            eprintln!("observe: {error}");
            return 1;
        }
    };
    let base = env::var("GRAFANA_URL").unwrap_or_else(|_| DEFAULT_GRAFANA_URL.to_string());
    let grafana = match Grafana::connect(base.trim_end_matches('/'), token.as_deref()) {
        Ok(grafana) => grafana,
        Err(error) => {
            eprintln!("observe: {error}");
            return 1;
        }
    };
    let result = match cmd {
        ObserveCmd::Spans { service } => grafana.spans(&service),
        ObserveCmd::Logs { service, grep } => grafana.logs(&service, grep.as_deref()),
        ObserveCmd::Metrics { query } => grafana.metrics(&query),
        ObserveCmd::Verify {
            service,
            instance,
            with_provider,
            since_seconds,
        } => grafana.verify(&service, &instance, with_provider, since_seconds),
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("observe: {error}");
            1
        }
    }
}

/// `GRAFANA_TOKEN_FILE` unset or empty = anonymous. Once it is set, the file
/// must yield a token; there is no fallback to anonymous access.
fn token_from_env() -> Result<Option<String>, String> {
    match env::var_os(TOKEN_FILE_ENV) {
        Some(path) if !path.is_empty() => read_token_file(Path::new(&path)).map(Some),
        _ => Ok(None),
    }
}

pub fn read_token_file(path: &Path) -> Result<String, String> {
    let contents = fs::read_to_string(path).map_err(|e| {
        format!(
            "{TOKEN_FILE_ENV}={} cannot be read ({e}); point it at a file holding a Grafana service-account token, or unset it for anonymous access",
            path.display()
        )
    })?;
    let token = contents.trim();
    if token.is_empty() {
        return Err(format!(
            "{TOKEN_FILE_ENV}={} is empty; write a Grafana service-account token into it, or unset it for anonymous access",
            path.display()
        ));
    }
    Ok(token.to_string())
}

/// One actionable line for a 401/403; never includes the token itself.
pub fn auth_hint(status: StatusCode, authenticated: bool) -> Option<String> {
    let hint = match (status, authenticated) {
        (StatusCode::UNAUTHORIZED, false) => format!(
            "Grafana requires authentication (401 Unauthorized); set {TOKEN_FILE_ENV} to a file holding a Grafana service-account token"
        ),
        (StatusCode::UNAUTHORIZED, true) => format!(
            "Grafana rejected the token from {TOKEN_FILE_ENV} (401 Unauthorized); replace it with a valid service-account token"
        ),
        (StatusCode::FORBIDDEN, false) => format!(
            "Grafana denied anonymous access (403 Forbidden); set {TOKEN_FILE_ENV} to a file holding a service-account token with Viewer access"
        ),
        (StatusCode::FORBIDDEN, true) => format!(
            "Grafana denied the token from {TOKEN_FILE_ENV} (403 Forbidden); the service account needs Viewer (datasource query) access"
        ),
        _ => return None,
    };
    Some(hint)
}

fn unreachable(base: &str, error: &reqwest::Error) -> String {
    format!(
        "Grafana unreachable at {base} ({}); check GRAFANA_URL (the shared LGTM address, or start the local fixture: docker compose --profile observability up -d lgtm)",
        error_chain(error)
    )
}

/// `reqwest` hides the cause (e.g. "Connection refused") in the source chain.
fn error_chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

enum Probe {
    /// TraceQL search inside the `--since-seconds` window.
    Traces(String),
    /// PromQL instant query that must return at least one sample.
    Series(String),
}

struct Check {
    item: String,
    probe: Probe,
}

struct Grafana {
    base: String,
    client: reqwest::blocking::Client,
    /// A token from `GRAFANA_TOKEN_FILE` is attached to every request.
    authenticated: bool,
}

impl Grafana {
    /// Health + datasource probes first so an absent or misconfigured LGTM is
    /// one clear line.
    fn connect(base: &str, token: Option<&str>) -> Result<Self, String> {
        let mut headers = HeaderMap::new();
        if let Some(token) = token {
            let mut value = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
                format!("{TOKEN_FILE_ENV} holds characters that are not valid in an HTTP header")
            })?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .default_headers(headers)
            .build()
            .map_err(|e| format!("cannot build HTTP client: {e}"))?;
        let grafana = Self {
            base: base.to_string(),
            client,
            authenticated: token.is_some(),
        };
        let health = grafana
            .client
            .get(format!("{base}/api/health"))
            .send()
            .map_err(|e| unreachable(base, &e))?;
        if !health.status().is_success() {
            return Err(format!(
                "Grafana at {base} is unhealthy (health status {}); check GRAFANA_URL",
                health.status()
            ));
        }
        for (uid, probe) in DATASOURCE_PROBES {
            grafana
                .get_json(&format!("/api/datasources/proxy/uid/{uid}{probe}"), &[])
                .map_err(|e| format!("datasource uid '{uid}' unusable: {e}"))?;
        }
        Ok(grafana)
    }

    fn get_json(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{}{path}", self.base);
        let response = self
            .client
            .get(&url)
            .query(query)
            .send()
            .map_err(|e| unreachable(&self.base, &e))?;
        let status = response.status();
        if let Some(hint) = auth_hint(status, self.authenticated) {
            return Err(hint);
        }
        let body = response
            .text()
            .map_err(|e| format!("GET {path} body: {e}"))?;
        if !status.is_success() {
            let first = body.trim().lines().next().unwrap_or_default();
            return Err(format!("GET {path} returned {status}: {first}"));
        }
        serde_json::from_str(&body).map_err(|e| format!("GET {path} invalid JSON: {e}"))
    }

    /// `window` = (start, end) unix seconds; Tempo rejects `start` without `end`.
    fn search_traces(
        &self,
        traceql: String,
        limit: u32,
        window: Option<(u64, u64)>,
    ) -> Result<Value, String> {
        let mut query = vec![("q", traceql), ("limit", limit.to_string())];
        if let Some((start, end)) = window {
            query.push(("start", start.to_string()));
            query.push(("end", end.to_string()));
        }
        self.get_json("/api/datasources/proxy/uid/tempo/api/search", &query)
    }

    fn prom_query(&self, query: &str) -> Result<Value, String> {
        self.get_json(
            "/api/datasources/proxy/uid/prometheus/api/v1/query",
            &[("query", query.to_string())],
        )
    }

    fn spans(&self, service: &str) -> Result<i32, String> {
        let body = self.search_traces(service_selector(service, None), SPAN_LIMIT, None)?;
        let counts = root_name_counts(&body);
        if counts.is_empty() {
            println!("no spans for service={service}; hint: run a journey with OTEL_EXPORTER_OTLP_ENDPOINT set on an otel-built server");
            return Ok(0);
        }
        for (name, count) in &counts {
            println!("span name={name} count={count}");
        }
        println!(
            "summary traces={} distinct_roots={}",
            counts.values().sum::<usize>(),
            counts.len()
        );
        // Root names hide nested spans; count traces containing each expected one.
        for span in EXPECTED_SPANS {
            let body =
                self.search_traces(service_selector(service, Some(span)), SPAN_LIMIT, None)?;
            let count = body["traces"].as_array().map_or(0, Vec::len);
            println!("nested span name={span} count={count}");
        }
        Ok(0)
    }

    fn logs(&self, service: &str, grep: Option<&str>) -> Result<i32, String> {
        let body = self.get_json(
            "/api/datasources/proxy/uid/loki/loki/api/v1/query_range",
            &[
                ("query", logql(service, grep)),
                ("limit", LOG_LIMIT.to_string()),
                ("direction", "backward".to_string()),
            ],
        )?;
        let lines = log_lines(&body);
        if lines.is_empty() {
            println!(
                "no log lines for service={service}{} (Loki default lookback is 1 hour)",
                grep.map(|g| format!(" grep={g:?}")).unwrap_or_default()
            );
            return Ok(0);
        }
        for (ts, line) in &lines {
            println!("{ts} {line}");
        }
        println!("summary lines={}", lines.len());
        Ok(0)
    }

    fn metrics(&self, query: &str) -> Result<i32, String> {
        let samples = prom_samples(&self.prom_query(query)?);
        if samples.is_empty() {
            println!("no series for query={query}");
            return Ok(0);
        }
        for sample in &samples {
            println!("{sample}");
        }
        println!("summary series={}", samples.len());
        Ok(0)
    }

    /// Every check is scoped to one server process (`service.name` +
    /// `service.instance.id`); checks not yet visible are re-polled until
    /// they pass or `VERIFY_WAIT` runs out.
    fn verify(
        &self,
        service: &str,
        instance: &str,
        with_provider: bool,
        since_seconds: u64,
    ) -> Result<i32, String> {
        let mut checks: Vec<Check> = EXPECTED_SPANS
            .iter()
            .map(|span| Check {
                item: format!("span name={span}"),
                probe: Probe::Traces(instance_selector(service, instance, span)),
            })
            .collect();
        // Order: `command` runs inside `http.request`, so one trace of this
        // instance holding both implies request→command order via span
        // parenting; no timestamp check.
        checks.push(Check {
            item: "chain http.request→command".to_string(),
            probe: Probe::Traces(format!(
                "{} && {}",
                instance_selector(service, instance, "http.request"),
                instance_selector(service, instance, "command")
            )),
        });
        let mut metrics = vec![COMMANDS_METRIC];
        if with_provider {
            metrics.push(PROVIDER_METRIC);
        } else {
            println!("SKIP {PROVIDER_METRIC} (--with-provider)");
        }
        checks.extend(metrics.into_iter().map(|metric| Check {
            item: format!("metric name={metric}"),
            probe: Probe::Series(metric_selector(metric, service, instance)),
        }));

        let deadline = Instant::now() + VERIFY_WAIT;
        let mut passed = vec![false; checks.len()];
        loop {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| format!("system clock: {e}"))?
                .as_secs();
            let window = (now.saturating_sub(since_seconds), now);
            for (check, passed) in checks.iter().zip(passed.iter_mut()) {
                if !*passed {
                    *passed = self.passes(check, window)?;
                }
            }
            let pending = passed.iter().filter(|passed| !**passed).count();
            let left = deadline.saturating_duration_since(Instant::now());
            if pending == 0 || left.is_zero() {
                break;
            }
            println!(
                "waiting for {pending} check(s), {}s left (metrics export every ~60s; trace search trails ingestion)",
                left.as_secs()
            );
            thread::sleep(VERIFY_POLL.min(left));
        }

        let mut failed = Vec::new();
        for (check, ok) in checks.iter().zip(passed) {
            report(&mut failed, &check.item, ok);
        }
        let scope = format!("service={service} instance={instance} since-seconds={since_seconds}");
        if failed.is_empty() {
            println!("verify PASS {scope}");
            Ok(0)
        } else {
            println!("verify FAIL {scope} missing={}", failed.join(","));
            Ok(1)
        }
    }

    fn passes(&self, check: &Check, window: (u64, u64)) -> Result<bool, String> {
        Ok(match &check.probe {
            Probe::Traces(traceql) => {
                has_traces(&self.search_traces(traceql.clone(), 1, Some(window))?)
            }
            Probe::Series(promql) => !prom_samples(&self.prom_query(promql)?).is_empty(),
        })
    }
}

fn report(failed: &mut Vec<String>, item: &str, ok: bool) {
    println!("{} {item}", if ok { "PASS" } else { "FAIL" });
    if !ok {
        failed.push(item.to_string());
    }
}

/// Tempo here rejects bare `name`; it must be combined with `.service.name`.
pub fn service_selector(service: &str, span: Option<&str>) -> String {
    let service = escape(service);
    match span {
        Some(span) => format!(
            "{{ .service.name = \"{service}\" && name = \"{}\" }}",
            escape(span)
        ),
        None => format!("{{ .service.name = \"{service}\" }}"),
    }
}

/// Spans named `span` emitted by exactly one server process.
pub fn instance_selector(service: &str, instance: &str, span: &str) -> String {
    format!(
        "{{ resource.service.name = \"{}\" && resource.service.instance.id = \"{}\" && name = \"{}\" }}",
        escape(service),
        escape(instance),
        escape(span)
    )
}

/// Prometheus' OTLP receiver (otel-lgtm 0.38.0, `promote_resource_attributes`
/// and `keep_identifying_resource_attributes`) labels every series with
/// `instance` = service.instance.id and `service_name` = service.name (plus
/// `job` = "<namespace>/<name>", `service_namespace`, `service_instance_id`).
/// `> 0` keeps only series of that process that actually counted something.
pub fn metric_selector(metric: &str, service: &str, instance: &str) -> String {
    format!(
        "{metric}{{service_name=\"{}\", instance=\"{}\"}} > 0",
        escape(service),
        escape(instance)
    )
}

fn has_traces(body: &Value) -> bool {
    body["traces"].as_array().is_some_and(|t| !t.is_empty())
}

/// Escape `\` and `"` for a double-quoted TraceQL/LogQL string literal.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn logql(service: &str, grep: Option<&str>) -> String {
    let selector = format!("{{service_name=\"{}\"}}", escape(service));
    match grep {
        Some(text) => format!("{selector} |= \"{}\"", escape(text)),
        None => selector,
    }
}

pub fn root_name_counts(body: &Value) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for trace in body["traces"].as_array().into_iter().flatten() {
        let name = trace["rootTraceName"].as_str().unwrap_or("<unknown>");
        *counts.entry(name.to_string()).or_insert(0) += 1;
    }
    counts
}

/// Loki values are `[ns_timestamp, line]`; newest first, capped at LOG_LIMIT.
pub fn log_lines(body: &Value) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = body["data"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|stream| stream["values"].as_array().into_iter().flatten())
        .filter_map(|v| Some((v[0].as_str()?.to_string(), v[1].as_str()?.to_string())))
        .collect();
    lines.sort_by(|a, b| {
        let key = |s: &str| s.parse::<u128>().unwrap_or(0);
        key(&b.0).cmp(&key(&a.0))
    });
    lines.truncate(LOG_LIMIT as usize);
    lines
}

/// One `series k=v ... value=V` line per Prometheus vector sample.
pub fn prom_samples(body: &Value) -> Vec<String> {
    body["data"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|series| {
            let labels: Vec<String> = series["metric"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default()))
                .collect();
            let value = series["value"][1].as_str().unwrap_or("?");
            format!("series {} value={value}", labels.join(" "))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_subcommands() {
        assert_eq!(
            parse(&args(&["spans"])).unwrap(),
            ObserveCmd::Spans {
                service: DEFAULT_SERVICE.into()
            }
        );
        assert_eq!(
            parse(&args(&["logs", "--grep", "backpressure"])).unwrap(),
            ObserveCmd::Logs {
                service: DEFAULT_SERVICE.into(),
                grep: Some("backpressure".into())
            }
        );
        assert_eq!(
            parse(&args(&["metrics", "--query", "commands_total"])).unwrap(),
            ObserveCmd::Metrics {
                query: "commands_total".into()
            }
        );
        assert_eq!(
            parse(&args(&[
                "verify",
                "--with-provider",
                "--service",
                "x",
                "--instance",
                "i-1",
                "--since-seconds",
                "60"
            ]))
            .unwrap(),
            ObserveCmd::Verify {
                service: "x".into(),
                instance: "i-1".into(),
                with_provider: true,
                since_seconds: 60
            }
        );
        assert_eq!(
            parse(&args(&["verify", "--instance", "i-1"])).unwrap(),
            ObserveCmd::Verify {
                service: DEFAULT_SERVICE.into(),
                instance: "i-1".into(),
                with_provider: false,
                since_seconds: 900
            }
        );
    }

    #[test]
    fn rejects_bad_args() {
        assert!(parse(&[]).is_err());
        assert!(parse(&args(&["metrics"])).is_err());
        assert!(parse(&args(&["spans", "--grep", "x"])).is_err());
        assert!(parse(&args(&["logs", "--grep"])).is_err());
        assert!(parse(&args(&["bogus"])).is_err());
        assert!(parse(&args(&["spans", "--instance", "i-1"])).is_err());
    }

    #[test]
    fn verify_never_runs_unscoped() {
        for list in [&["verify"][..], &["verify", "--instance", " "]] {
            let error = parse(&args(list)).unwrap_err();
            assert!(error.contains("--instance"), "{error}");
        }
    }

    #[test]
    fn verify_queries_are_scoped_to_one_instance() {
        assert_eq!(
            instance_selector("ideapot-server", "i-1", "command"),
            r#"{ resource.service.name = "ideapot-server" && resource.service.instance.id = "i-1" && name = "command" }"#
        );
        assert_eq!(
            metric_selector("commands_total", "ideapot-server", r#"i"1"#),
            r#"commands_total{service_name="ideapot-server", instance="i\"1"} > 0"#
        );
    }

    fn temp_file(name: &str, contents: Option<&str>) -> std::path::PathBuf {
        let path = env::temp_dir().join(format!("xtask-observe-{}-{name}", std::process::id()));
        let _ = fs::remove_file(&path);
        if let Some(contents) = contents {
            fs::write(&path, contents).unwrap();
        }
        path
    }

    #[test]
    fn token_file_must_yield_a_token() {
        let missing = temp_file("missing", None);
        let error = read_token_file(&missing).unwrap_err();
        assert!(
            error.contains("GRAFANA_TOKEN_FILE") && error.contains("cannot be read"),
            "{error}"
        );

        let empty = temp_file("empty", Some(" \n"));
        let error = read_token_file(&empty).unwrap_err();
        assert!(error.contains("is empty"), "{error}");

        let token = temp_file("token", Some("  glsa_abc \n"));
        assert_eq!(read_token_file(&token).unwrap(), "glsa_abc");
        for path in [empty, token] {
            fs::remove_file(path).unwrap();
        }
    }

    /// A Grafana stand-in: `/api/health` is 200, every other request gets
    /// `status`; reports each rejected request's Authorization header.
    fn stub_grafana(status: u16) -> (String, std::sync::mpsc::Receiver<Option<String>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (seen, received) = std::sync::mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut authorization = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("authorization") {
                            authorization = Some(value.trim().to_string());
                        }
                    }
                }
                let code = if request_line.starts_with("GET /api/health ") {
                    200
                } else {
                    let _ = seen.send(authorization);
                    status
                };
                write!(
                    stream,
                    "HTTP/1.1 {code} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                )
                .unwrap();
            }
        });
        (base, received)
    }

    #[test]
    fn auth_failures_name_the_token_file_without_leaking_the_token() {
        let (base, seen) = stub_grafana(401);
        let error = Grafana::connect(&base, Some("s3cret-token")).err().unwrap();
        assert!(
            error.contains("GRAFANA_TOKEN_FILE") && error.contains("401"),
            "{error}"
        );
        assert!(!error.contains("s3cret-token"), "{error}");
        assert!(!error.contains('\n'), "{error}");
        assert_eq!(seen.recv().unwrap().as_deref(), Some("Bearer s3cret-token"));

        let (base, seen) = stub_grafana(403);
        let error = Grafana::connect(&base, None).err().unwrap();
        assert!(
            error.contains("GRAFANA_TOKEN_FILE") && error.contains("403"),
            "{error}"
        );
        assert_eq!(seen.recv().unwrap(), None);
    }

    #[test]
    fn builds_verified_query_shapes() {
        assert_eq!(
            service_selector("ideapot-server", Some("command")),
            r#"{ .service.name = "ideapot-server" && name = "command" }"#
        );
        assert_eq!(
            logql("ideapot-server", Some(r#"a"b"#)),
            r#"{service_name="ideapot-server"} |= "a\"b""#
        );
        assert_eq!(
            service_selector(r#"s"x"#, Some(r"n\")),
            r#"{ .service.name = "s\"x" && name = "n\\" }"#
        );
    }

    #[test]
    fn formats_responses() {
        let traces = json!({"traces": [
            {"rootTraceName": "http.request"}, {"rootTraceName": "http.request"}, {"rootTraceName": "command"}
        ]});
        let counts = root_name_counts(&traces);
        assert_eq!(counts["http.request"], 2);
        assert_eq!(counts["command"], 1);

        let loki = json!({"data": {"result": [
            {"values": [["1", "old"], ["3", "new"]]}, {"values": [["2", "mid"]]}
        ]}});
        let lines: Vec<String> = log_lines(&loki).into_iter().map(|(_, l)| l).collect();
        assert_eq!(lines, ["new", "mid", "old"]);

        let prom = json!({"data": {"result": [
            {"metric": {"__name__": "commands_total", "outcome": "ok"}, "value": [1.0, "4"]}
        ]}});
        assert_eq!(
            prom_samples(&prom),
            ["series __name__=commands_total outcome=ok value=4"]
        );
    }
}
