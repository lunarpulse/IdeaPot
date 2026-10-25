//! `cargo xtask observe` — read-only Grafana/Tempo/Loki/Prometheus queries so
//! agents can verify journeys without a browser. Prints metadata only (span
//! names, labels, log lines); never mutates Grafana.

use std::collections::BTreeMap;
use std::env;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

const DEFAULT_GRAFANA_URL: &str = "http://localhost:3000";
const DEFAULT_SERVICE: &str = "ideapot-server";
const LOG_LIMIT: u32 = 50;
const SPAN_LIMIT: u32 = 100;
const DEFAULT_SINCE_SECONDS: u64 = 900;
/// Spans emitted by 10.2 instrumentation that one journey must produce.
pub const EXPECTED_SPANS: [&str; 4] = [
    "http.request",
    "command",
    "sse.connection",
    "acquire_command_guard",
];
const COMMANDS_METRIC: &str = "commands_total";
const PROVIDER_METRIC: &str = "provider_requests_total";
const DATASOURCES: [&str; 3] = ["tempo", "loki", "prometheus"];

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
        with_provider: bool,
        since_seconds: u64,
    },
}

pub fn usage() -> &'static str {
    "usage: cargo xtask observe <spans [--service S] | logs [--service S] [--grep TEXT] | metrics --query PROMQL | verify [--service S] [--with-provider] [--since-seconds N (default 900; spans only, metric checks unwindowed)]>  (GRAFANA_URL, default http://localhost:3000)"
}

pub fn parse(args: &[String]) -> Result<ObserveCmd, String> {
    let (sub, rest) = args.split_first().ok_or("missing observe subcommand")?;
    let mut service = DEFAULT_SERVICE.to_string();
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
        "verify" => Ok(ObserveCmd::Verify {
            service,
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
    let base = env::var("GRAFANA_URL").unwrap_or_else(|_| DEFAULT_GRAFANA_URL.to_string());
    let grafana = match Grafana::connect(base.trim_end_matches('/')) {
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
            with_provider,
            since_seconds,
        } => grafana.verify(&service, with_provider, since_seconds),
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("observe: {error}");
            1
        }
    }
}

struct Grafana {
    base: String,
    client: reqwest::blocking::Client,
}

impl Grafana {
    /// Health + datasource check first so an absent LGTM is one clear line.
    fn connect(base: &str) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| format!("cannot build HTTP client: {e}"))?;
        let grafana = Self {
            base: base.to_string(),
            client,
        };
        let unreachable = |detail: String| {
            format!(
                "Grafana unreachable at {base} ({detail}); start LGTM: docker compose --profile observability up -d lgtm (or set GRAFANA_URL)"
            )
        };
        let health = grafana
            .client
            .get(format!("{base}/api/health"))
            .send()
            .map_err(|e| unreachable(e.to_string()))?;
        if !health.status().is_success() {
            return Err(unreachable(format!("health status {}", health.status())));
        }
        let sources = grafana
            .get_json("/api/datasources", &[])
            .map_err(|e| unreachable(format!("datasources: {e}")))?;
        let uids: Vec<&str> = sources
            .as_array()
            .map(|a| a.iter().filter_map(|d| d["uid"].as_str()).collect())
            .unwrap_or_default();
        let missing: Vec<&str> = DATASOURCES
            .iter()
            .copied()
            .filter(|uid| !uids.contains(uid))
            .collect();
        if !missing.is_empty() {
            return Err(unreachable(format!(
                "datasource uid(s) missing: {}",
                missing.join(",")
            )));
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
            .map_err(|e| format!("GET {path} failed: {e}"))?;
        let status = response.status();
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

    fn verify(
        &self,
        service: &str,
        with_provider: bool,
        since_seconds: u64,
    ) -> Result<i32, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("system clock: {e}"))?
            .as_secs();
        let start = Some((now.saturating_sub(since_seconds), now));
        let mut failed = Vec::new();
        for span in EXPECTED_SPANS {
            let body = self.search_traces(service_selector(service, Some(span)), 1, start)?;
            report(&mut failed, &format!("span name={span}"), has_traces(&body));
        }
        // Order: `command` runs inside `http.request`, so a trace holding both
        // implies request→command order via span parenting; no timestamp check.
        let chain = format!(
            "{} && {{ name = \"command\" }}",
            service_selector(service, Some("http.request"))
        );
        let body = self.search_traces(chain, 1, start)?;
        report(&mut failed, "chain http.request→command", has_traces(&body));
        // Metric series carry no process/service identity (the `service` label
        // is the application service handling a command), so metric checks are
        // process-global and not windowed by --since-seconds.
        let mut metrics = vec![COMMANDS_METRIC];
        if with_provider {
            metrics.push(PROVIDER_METRIC);
        } else {
            println!("SKIP {PROVIDER_METRIC} (--with-provider)");
        }
        for metric in metrics {
            let found = !prom_samples(&self.prom_query(metric)?).is_empty();
            report(&mut failed, &format!("metric name={metric}"), found);
        }
        if failed.is_empty() {
            println!("verify PASS service-spans={service} metrics=global");
            Ok(0)
        } else {
            println!(
                "verify FAIL service-spans={service} metrics=global missing={}",
                failed.join(",")
            );
            Ok(1)
        }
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
                "--since-seconds",
                "60"
            ]))
            .unwrap(),
            ObserveCmd::Verify {
                service: "x".into(),
                with_provider: true,
                since_seconds: 60
            }
        );
        assert_eq!(
            parse(&args(&["verify"])).unwrap(),
            ObserveCmd::Verify {
                service: DEFAULT_SERVICE.into(),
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
