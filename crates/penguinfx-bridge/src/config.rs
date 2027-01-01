//! Configuration: `config.toml` is the source of truth, environment is an
//! explicit override layer.
//!
//! Precedence, lowest to highest:
//!
//!   built-in defaults  <  config.toml  <  environment
//!
//! An environment variable takes effect only when it is present. An absent
//! variable leaves a configured value in place. Tokens are the one exception:
//! an explicitly empty token is meaningful (it disables authentication), so
//! tokens are read with `present` semantics rather than `non-empty` semantics.
//!
//! Instance-level overrides use `PFX_INSTANCE_<ID>_<KEY>`, where `<ID>` is the
//! instance id upper-cased with every non-alphanumeric byte replaced by `_`.
//! That escape hatch exists for container deployments that cannot mount a
//! config file; it cannot create instances, only adjust declared ones.

use std::path::PathBuf;
use std::sync::OnceLock;

use serde::Deserialize;

pub(crate) const DEFAULT_ADDR: &str = "127.0.0.1:8080";

/// How one event reaches the downstream bots.
///
/// `Broadcast` hands the same event to everyone; `Balance` hands it to exactly
/// one instance, chosen by weight. The default is broadcast: a bridge that
/// quietly drops events for some bots would be the wrong default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dispatch {
    Broadcast,
    Balance,
}

impl Dispatch {
    fn parse(raw: &str) -> Result<Dispatch, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "broadcast" | "fanout" => Ok(Dispatch::Broadcast),
            "balance" | "lb" | "load-balance" | "load_balance" => Ok(Dispatch::Balance),
            other => Err(format!(
                "unknown dispatch mode `{other}` (expected `broadcast` or `balance`)"
            )),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Dispatch::Broadcast => "broadcast",
            Dispatch::Balance => "balance",
        }
    }
}
pub(crate) const DEFAULT_WS_PATH: &str = "/ws";
pub(crate) const DEFAULT_QUEUE: usize = 1024;

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub(crate) struct ServerCfg {
    pub(crate) addr: Option<String>,
    pub(crate) token: Option<String>,
    pub(crate) transports: Option<Vec<String>>,
    pub(crate) ws_path: Option<String>,
    pub(crate) webhook_url: Option<String>,
    pub(crate) webhook_token: Option<String>,
    pub(crate) pins_file: Option<String>,
    pub(crate) event_queue: Option<usize>,
    pub(crate) ignore_self_message: Option<bool>,
    pub(crate) dispatch: Option<String>,
    /// Strict mode: the compatibility manifest has to pass before the
    /// bridge opens a socket.
    pub(crate) require_manifest_pass: Option<bool>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub(crate) struct InstanceCfg {
    pub(crate) id: Option<String>,
    pub(crate) token: Option<String>,
    pub(crate) transports: Option<Vec<String>>,
    pub(crate) webhook_url: Option<String>,
    pub(crate) webhook_token: Option<String>,
    pub(crate) ignore_self_message: Option<bool>,
    /// Relative share in balance mode. `rps` is the same number expressed as
    /// a target rate; set one or the other, not both.
    pub(crate) weight: Option<f64>,
    pub(crate) rps: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct FileCfg {
    pub(crate) server: ServerCfg,
    pub(crate) instance: Vec<InstanceCfg>,
}

/// One downstream bot. The QQ account is shared; only the subscription side
/// is per instance.
#[derive(Debug, Clone)]
pub(crate) struct Instance {
    pub(crate) id: String,
    pub(crate) token: String,
    pub(crate) transports: Vec<String>,
    pub(crate) webhook_url: String,
    pub(crate) webhook_token: String,
    pub(crate) ignore_self_message: bool,
    /// Share of events in balance mode. 1.0 means an even split.
    pub(crate) weight: f64,
}

impl Instance {
    pub(crate) fn uses(&self, transport: &str) -> bool {
        self.transports.iter().any(|t| t == transport)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Runtime {
    pub(crate) addr: String,
    pub(crate) ws_path: String,
    pub(crate) pins_file: String,
    pub(crate) event_queue: usize,
    pub(crate) dispatch: Dispatch,
    pub(crate) instances: Vec<Instance>,
    pub(crate) require_manifest_pass: bool,
    pub(crate) source: String,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

pub(crate) fn install(rt: Runtime) -> &'static Runtime {
    let _ = RUNTIME.set(rt);
    RUNTIME.get().expect("configuration installed")
}

pub(crate) fn runtime() -> &'static Runtime {
    RUNTIME.get().expect("configuration loaded")
}

pub(crate) fn instance(idx: usize) -> Option<&'static Instance> {
    RUNTIME.get().and_then(|rt| rt.instances.get(idx))
}

pub(crate) fn dispatch() -> Dispatch {
    RUNTIME
        .get()
        .map(|rt| rt.dispatch)
        .unwrap_or(Dispatch::Broadcast)
}

/// Strict mode: refuse to start unless the compatibility manifest passes.
pub(crate) fn require_manifest_pass() -> bool {
    RUNTIME
        .get()
        .map(|rt| rt.require_manifest_pass)
        .unwrap_or(false)
}

pub(crate) fn event_queue() -> usize {
    RUNTIME
        .get()
        .map(|rt| rt.event_queue)
        .unwrap_or(DEFAULT_QUEUE)
}

pub(crate) fn pins_file() -> String {
    RUNTIME
        .get()
        .map(|rt| rt.pins_file.clone())
        .unwrap_or_default()
}

pub(crate) fn ws_path() -> String {
    RUNTIME
        .get()
        .map(|rt| rt.ws_path.clone())
        .unwrap_or_else(|| DEFAULT_WS_PATH.to_string())
}

/// Policy used by the bridge's own `#pfx` reply, which answers once per
/// account rather than once per downstream.
pub(crate) fn default_ignore_self() -> bool {
    RUNTIME
        .get()
        .and_then(|rt| rt.instances.first())
        .map(|i| i.ignore_self_message)
        .unwrap_or(true)
}

fn config_path() -> Result<Option<PathBuf>, String> {
    if let Ok(p) = std::env::var("PFX_CONFIG") {
        if !p.trim().is_empty() {
            let path = PathBuf::from(p);
            if !path.exists() {
                return Err(format!(
                    "PFX_CONFIG points at missing file {}",
                    path.display()
                ));
            }
            return Ok(Some(path));
        }
    }

    let mut candidates = vec![
        PathBuf::from("configs/config.toml"),
        PathBuf::from("../configs/config.toml"),
    ];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        candidates.push(dir.join("config.toml"));
        candidates.push(dir.join("../configs/config.toml"));
    }
    Ok(candidates.into_iter().find(|p| p.exists()))
}

pub(crate) fn load() -> Result<Runtime, String> {
    let (file, source) = match config_path()? {
        Some(path) => {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("read {}: {e}", path.display()))?;
            let parsed: FileCfg =
                toml::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
            (parsed, path.display().to_string())
        }
        None => (FileCfg::default(), "<built-in defaults>".to_string()),
    };
    resolve(file, &|key| std::env::var(key).ok(), &source)
}

fn normalize_transports(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "none")
        .collect()
}

fn normalize_list(raw: &[String]) -> Vec<String> {
    raw.iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "none")
        .collect()
}

fn parse_bool(raw: &str, default: bool) -> bool {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => default,
        "0" | "false" | "no" | "off" => false,
        _ => true,
    }
}

fn env_key(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn resolve(
    file: FileCfg,
    env: &dyn Fn(&str) -> Option<String>,
    source: &str,
) -> Result<Runtime, String> {
    let mut problems: Vec<String> = Vec::new();

    let addr = env("BRIDGE_ADDR")
        .filter(|v| !v.trim().is_empty())
        .or_else(|| file.server.addr.clone())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_ADDR.to_string());

    let token = match env("BRIDGE_TOKEN") {
        Some(v) => v,
        None => file.server.token.clone().unwrap_or_default(),
    };

    let transports = match env("MILKY_TRANSPORT").filter(|v| !v.trim().is_empty()) {
        Some(v) => normalize_transports(&v),
        None => match &file.server.transports {
            Some(list) => normalize_list(list),
            None => vec!["sse".to_string()],
        },
    };

    let ws_path = env("MILKY_WS_PATH")
        .filter(|v| !v.trim().is_empty())
        .or_else(|| file.server.ws_path.clone())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_WS_PATH.to_string());

    let webhook_url = env("MILKY_WEBHOOK_URL")
        .filter(|v| !v.trim().is_empty())
        .or_else(|| file.server.webhook_url.clone())
        .unwrap_or_default();

    let webhook_token = match env("MILKY_WEBHOOK_TOKEN") {
        Some(v) => v,
        None => file.server.webhook_token.clone().unwrap_or_default(),
    };

    let pins_file = env("PINS_FILE")
        .filter(|v| !v.trim().is_empty())
        .or_else(|| file.server.pins_file.clone())
        .unwrap_or_default();

    let event_queue = env("PFX_EVENT_QUEUE")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .or(file.server.event_queue)
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_QUEUE);

    let ignore_self = match env("IGNORE_SELF_MESSAGE") {
        Some(v) => parse_bool(&v, true),
        None => file.server.ignore_self_message.unwrap_or(true),
    };

    let dispatch = Dispatch::parse(
        &env("PFX_DISPATCH")
            .or_else(|| file.server.dispatch.clone())
            .unwrap_or_default(),
    )?;

    let require_manifest_pass = match env("PFX_REQUIRE_MANIFEST_PASS") {
        Some(v) => parse_bool(&v, false),
        None => file.server.require_manifest_pass.unwrap_or(false),
    };

    let mut instances: Vec<Instance> = Vec::new();
    if file.instance.is_empty() {
        // Upgrade path: a deployment with no [[instance]] blocks keeps
        // behaving exactly like the single-bot build.
        instances.push(Instance {
            id: "default".to_string(),
            token: token.clone(),
            transports: transports.clone(),
            webhook_url: webhook_url.clone(),
            webhook_token: webhook_token.clone(),
            ignore_self_message: ignore_self,
            weight: 1.0,
        });
    } else {
        for (idx, cfg) in file.instance.iter().enumerate() {
            let id = cfg.id.clone().unwrap_or_default().trim().to_string();
            if id.is_empty() {
                problems.push(format!("instance #{idx} has no id"));
                continue;
            }
            let weight = match (cfg.weight, cfg.rps) {
                (Some(_), Some(_)) => {
                    problems.push(format!(
                        "instance `{id}` sets both weight and rps; keep one"
                    ));
                    1.0
                }
                (None, Some(rps)) => rps,
                (Some(w), None) => w,
                (None, None) => 1.0,
            };
            instances.push(Instance {
                id,
                token: cfg.token.clone().unwrap_or_else(|| token.clone()),
                transports: cfg
                    .transports
                    .as_ref()
                    .map(|v| normalize_list(v))
                    .unwrap_or_else(|| transports.clone()),
                webhook_url: cfg
                    .webhook_url
                    .clone()
                    .unwrap_or_else(|| webhook_url.clone()),
                webhook_token: cfg
                    .webhook_token
                    .clone()
                    .unwrap_or_else(|| webhook_token.clone()),
                ignore_self_message: cfg.ignore_self_message.unwrap_or(ignore_self),
                weight,
            });
        }
    }

    for inst in instances.iter_mut() {
        let prefix = format!("PFX_INSTANCE_{}_", env_key(&inst.id));
        if let Some(v) = env(&format!("{prefix}TOKEN")) {
            inst.token = v;
        }
        if let Some(v) = env(&format!("{prefix}TRANSPORTS")).filter(|v| !v.trim().is_empty()) {
            inst.transports = normalize_transports(&v);
        }
        if let Some(v) = env(&format!("{prefix}WEBHOOK_URL")) {
            inst.webhook_url = v;
        }
        if let Some(v) = env(&format!("{prefix}WEBHOOK_TOKEN")) {
            inst.webhook_token = v;
        }
        if let Some(v) = env(&format!("{prefix}IGNORE_SELF_MESSAGE")) {
            inst.ignore_self_message = parse_bool(&v, inst.ignore_self_message);
        }
        let env_rps = env(&format!("{prefix}RPS")).and_then(|v| v.trim().parse::<f64>().ok());
        let env_weight = env(&format!("{prefix}WEIGHT")).and_then(|v| v.trim().parse::<f64>().ok());
        if let Some(w) = env_rps.or(env_weight) {
            inst.weight = w;
        }
    }

    for i in 0..instances.len() {
        for j in (i + 1)..instances.len() {
            if instances[i].id == instances[j].id {
                problems.push(format!("duplicate instance id `{}`", instances[i].id));
            }
        }
    }

    let auth_on = instances.iter().any(|i| !i.token.is_empty());
    if auth_on {
        for inst in &instances {
            if inst.token.is_empty() {
                problems.push(format!(
                    "instance `{}` has no token while authentication is enabled",
                    inst.id
                ));
            }
        }
        for i in 0..instances.len() {
            for j in (i + 1)..instances.len() {
                if !instances[i].token.is_empty() && instances[i].token == instances[j].token {
                    problems.push(format!(
                        "instances `{}` and `{}` share one token; identity would be ambiguous",
                        instances[i].id, instances[j].id
                    ));
                }
            }
        }
    }

    for inst in &instances {
        if !inst.weight.is_finite() || inst.weight <= 0.0 {
            problems.push(format!(
                "instance `{}` has weight {}; it must be a positive number",
                inst.id, inst.weight
            ));
        }
    }

    if dispatch == Dispatch::Balance {
        let total: f64 = instances.iter().map(|i| i.weight).sum();
        if !total.is_finite() || total <= 0.0 {
            problems.push(
                "balance mode needs at least one instance with a positive weight".to_string(),
            );
        }
    }

    if !problems.is_empty() {
        return Err(problems.join("; "));
    }

    Ok(Runtime {
        addr,
        ws_path,
        pins_file,
        event_queue,
        dispatch,
        instances,
        require_manifest_pass,
        source: source.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key: &str| owned.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn empty_file_yields_one_implicit_instance() {
        let rt = resolve(FileCfg::default(), &no_env, "<test>").unwrap();
        assert_eq!(rt.instances.len(), 1);
        assert_eq!(rt.instances[0].id, "default");
        assert_eq!(rt.instances[0].transports, vec!["sse".to_string()]);
        assert!(rt.instances[0].token.is_empty());
        assert_eq!(rt.addr, DEFAULT_ADDR);
        assert_eq!(rt.event_queue, DEFAULT_QUEUE);
    }

    #[test]
    fn require_manifest_pass_defaults_off_and_follows_file_and_env() {
        let rt = resolve(FileCfg::default(), &no_env, "<test>").unwrap();
        assert!(!rt.require_manifest_pass);

        let file: FileCfg = toml::from_str("[server]\nrequire_manifest_pass = true\n").unwrap();
        let rt = resolve(file, &no_env, "<test>").unwrap();
        assert!(rt.require_manifest_pass);

        let file: FileCfg = toml::from_str("[server]\nrequire_manifest_pass = true\n").unwrap();
        let rt = resolve(
            file,
            &env_of(&[("PFX_REQUIRE_MANIFEST_PASS", "0")]),
            "<test>",
        )
        .unwrap();
        assert!(!rt.require_manifest_pass);

        let rt = resolve(
            FileCfg::default(),
            &env_of(&[("PFX_REQUIRE_MANIFEST_PASS", "1")]),
            "<test>",
        )
        .unwrap();
        assert!(rt.require_manifest_pass);
    }

    #[test]
    fn instances_inherit_server_defaults() {
        let file: FileCfg = toml::from_str(
            r#"
            [server]
            token = "root-token"
            transports = ["sse", "ws"]

            [[instance]]
            id = "alpha"
            token = "alpha-token"

            [[instance]]
            id = "beta"
            token = "beta-token"
            transports = ["webhook"]
            webhook_url = "http://127.0.0.1:9001/event"
            ignore_self_message = false
            "#,
        )
        .unwrap();
        let rt = resolve(file, &no_env, "<test>").unwrap();
        assert_eq!(rt.instances.len(), 2);
        assert_eq!(rt.instances[0].transports, vec!["sse", "ws"]);
        assert!(rt.instances[0].ignore_self_message);
        assert_eq!(rt.instances[1].transports, vec!["webhook"]);
        assert_eq!(rt.instances[1].webhook_url, "http://127.0.0.1:9001/event");
        assert!(!rt.instances[1].ignore_self_message);
    }

    #[test]
    fn env_overrides_file_and_instance_escape_hatch_works() {
        let file: FileCfg = toml::from_str(
            r#"
            [server]
            addr = "127.0.0.1:8080"
            token = "root-token"

            [[instance]]
            id = "alpha"
            token = "alpha-token"
            "#,
        )
        .unwrap();
        let env = env_of(&[
            ("BRIDGE_ADDR", "0.0.0.0:9000"),
            ("MILKY_TRANSPORT", "ws"),
            ("PFX_INSTANCE_ALPHA_TOKEN", "rotated"),
            ("PFX_INSTANCE_ALPHA_TRANSPORTS", "sse,webhook"),
        ]);
        let rt = resolve(file, &env, "<test>").unwrap();
        assert_eq!(rt.addr, "0.0.0.0:9000");
        assert_eq!(rt.instances[0].token, "rotated");
        assert_eq!(
            rt.instances[0].transports,
            vec!["sse".to_string(), "webhook".to_string()]
        );
    }

    #[test]
    fn absent_env_never_clears_configured_token() {
        let file: FileCfg = toml::from_str(
            r#"
            [server]
            token = "keep-me"
            "#,
        )
        .unwrap();
        let rt = resolve(file, &no_env, "<test>").unwrap();
        assert_eq!(rt.instances[0].token, "keep-me");
    }

    #[test]
    fn explicit_empty_env_token_disables_auth() {
        let file: FileCfg = toml::from_str(
            r#"
            [server]
            token = "keep-me"
            "#,
        )
        .unwrap();
        let env = env_of(&[("BRIDGE_TOKEN", "")]);
        let rt = resolve(file, &env, "<test>").unwrap();
        assert!(rt.instances[0].token.is_empty());
    }

    #[test]
    fn shared_token_is_rejected() {
        let file: FileCfg = toml::from_str(
            r#"
            [server]
            token = "root-token"

            [[instance]]
            id = "alpha"

            [[instance]]
            id = "beta"
            "#,
        )
        .unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("share one token"), "{err}");
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let file: FileCfg = toml::from_str(
            r#"
            [[instance]]
            id = "same"
            token = "a"

            [[instance]]
            id = "same"
            token = "b"
            "#,
        )
        .unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("duplicate instance id"), "{err}");
    }

    #[test]
    fn missing_token_while_auth_enabled_is_rejected() {
        let file: FileCfg = toml::from_str(
            r#"
            [[instance]]
            id = "alpha"
            token = "a"

            [[instance]]
            id = "beta"
            "#,
        )
        .unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("has no token"), "{err}");
    }

    #[test]
    fn dispatch_defaults_to_broadcast_and_parses_balance() {
        let rt = resolve(FileCfg::default(), &no_env, "<test>").unwrap();
        assert_eq!(rt.dispatch, Dispatch::Broadcast);

        let file: FileCfg = toml::from_str(
            "[server]\ndispatch = \"balance\"\n\n[[instance]]\nid = \"a\"\ntoken = \"a-token\"\n",
        )
        .unwrap();
        let rt = resolve(file, &no_env, "<test>").unwrap();
        assert_eq!(rt.dispatch, Dispatch::Balance);
    }

    #[test]
    fn dispatch_comes_from_env_when_present() {
        let file: FileCfg = toml::from_str(
            "[server]\ndispatch = \"broadcast\"\n\n[[instance]]\nid = \"a\"\ntoken = \"a-token\"\n",
        )
        .unwrap();
        let env = env_of(&[("PFX_DISPATCH", "balance")]);
        let rt = resolve(file, &env, "<test>").unwrap();
        assert_eq!(rt.dispatch, Dispatch::Balance);
    }

    #[test]
    fn unknown_dispatch_is_rejected() {
        let file: FileCfg = toml::from_str("[server]\ndispatch = \"random\"\n").unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("unknown dispatch mode"), "{err}");
    }

    #[test]
    fn rps_becomes_the_weight() {
        let file: FileCfg = toml::from_str(
            "[server]\n\n[[instance]]\nid = \"a\"\ntoken = \"a-token\"\nrps = 20\n\n[[instance]]\nid = \"b\"\ntoken = \"b-token\"\nweight = 2.5\n",
        )
        .unwrap();
        let rt = resolve(file, &no_env, "<test>").unwrap();
        assert_eq!(rt.instances[0].weight, 20.0);
        assert_eq!(rt.instances[1].weight, 2.5);
    }

    #[test]
    fn weight_and_rps_together_are_rejected() {
        let file: FileCfg = toml::from_str(
            "[server]\n\n[[instance]]\nid = \"a\"\ntoken = \"a-token\"\nrps = 10\nweight = 2\n",
        )
        .unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("both weight and rps"), "{err}");
    }

    #[test]
    fn non_positive_weight_is_rejected() {
        let file: FileCfg = toml::from_str(
            "[server]\n\n[[instance]]\nid = \"a\"\ntoken = \"a-token\"\nweight = 0\n",
        )
        .unwrap();
        let err = resolve(file, &no_env, "<test>").unwrap_err();
        assert!(err.contains("positive number"), "{err}");
    }
}
