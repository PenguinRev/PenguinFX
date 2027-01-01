//! QQ 版本闸门。
//!
//! 注入前先核对客户端版本是否落在清单的 `knownBadVersions` 里。版本号
//! 取自 QQ 自己的 `resources/app/package.json`，Linux、Windows 与容器里走
//! 同一条路，安装目录靠环境变量与平台默认值定位。
//!
//! 清单在启动时先拉仓库的 raw 地址，带超时；取不到再读随包分发的本地副本，
//! 本地副本按发布节奏走，可能落后于仓库。`PFX_COMPAT_URL` 换地址，
//! `PFX_COMPAT_MANIFEST` 指向本地文件。两者都拿不到时，
//! `require_manifest_pass` 决定是拒绝启动还是放行并警告。

use serde_json::Value;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

/// 清单的默认来源，与仓库里的 `compat/qq.json` 是同一份。
const DEFAULT_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/PenguinRev/PenguinFX/main/compat/qq.json";

/// 拉取清单的超时：连接与整体各 5 秒，注入流程不该被网络拖住。
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub struct QqVersion {
    pub version: String,
    pub build: Option<String>,
    pub platform: String,
}

/// 当前平台标识，取值与清单里的 `platform` 字段一致。
pub fn current_platform() -> String {
    match std::env::consts::OS {
        "linux" => "linux".to_string(),
        "windows" => "windows".to_string(),
        other => other.to_string(),
    }
}

impl QqVersion {
    pub fn display(&self) -> String {
        match &self.build {
            Some(b) => format!("{}+{}", self.version, b),
            None => self.version.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub allow: bool,
    pub warn: bool,
    pub reason: String,
}

fn permit(reason: impl Into<String>) -> Verdict {
    Verdict {
        allow: true,
        warn: false,
        reason: reason.into(),
    }
}

fn permit_warn(reason: impl Into<String>) -> Verdict {
    Verdict {
        allow: true,
        warn: true,
        reason: reason.into(),
    }
}

fn deny(reason: impl Into<String>) -> Verdict {
    Verdict {
        allow: false,
        warn: false,
        reason: reason.into(),
    }
}

/// 候选安装目录，环境变量优先，其次平台默认值。
pub fn install_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();

    if let Ok(dir) = std::env::var("QQ_INSTALL_DIR") {
        if !dir.trim().is_empty() {
            out.push(PathBuf::from(dir));
        }
    }

    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(root) = std::env::var(base) {
                let root = PathBuf::from(root);
                out.push(root.join("Tencent").join("QQNT"));
                out.push(root.join("QQNT"));
            }
        }
    } else {
        for dir in ["/opt/QQ", "/opt/qq", "/usr/share/QQ", "/usr/lib/QQ"] {
            out.push(PathBuf::from(dir));
        }
    }

    out
}

/// 从 `<root>/resources/app/package.json` 读版本；Electron 应用都有这一份。
pub fn detect() -> Option<QqVersion> {
    for root in install_roots() {
        let pkg = root.join("resources").join("app").join("package.json");
        let Ok(text) = std::fs::read_to_string(&pkg) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(version) = value.get("version").and_then(|v| v.as_str()) else {
            continue;
        };
        let build = ["buildVersion", "build", "buildNumber"]
            .iter()
            .find_map(|key| match value.get(*key) {
                Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            });
        return Some(QqVersion {
            version: version.to_string(),
            build,
            platform: current_platform(),
        });
    }
    None
}

pub fn manifest_url() -> String {
    std::env::var("PFX_COMPAT_URL").unwrap_or_else(|_| DEFAULT_MANIFEST_URL.to_string())
}

/// 本地清单路径：`PFX_COMPAT_MANIFEST` 优先，其次找随包分发的那一份。
pub fn local_manifest() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("PFX_COMPAT_MANIFEST") {
        if !raw.trim().is_empty() {
            return Some(PathBuf::from(raw));
        }
    }
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    [
        base.join("compat/qq.json"),
        base.join("../compat/qq.json"),
        PathBuf::from("compat/qq.json"),
    ]
    .into_iter()
    .find(|candidate| candidate.exists())
}

fn fetch_manifest(url: &str) -> Option<Value> {
    let client = reqwest::blocking::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .connect_timeout(FETCH_TIMEOUT)
        .build()
        .ok()?;
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    serde_json::from_str(&response.text().ok()?).ok()
}

static VERDICT: OnceLock<Verdict> = OnceLock::new();

/// 注入前的总闸门。本地清单与远程清单都是候选，任一通过即放行；
/// 两者都拿不到时，严格模式拒绝，宽松模式放行并警告。
pub fn gate() -> Verdict {
    VERDICT.get_or_init(evaluate).clone()
}

fn judge(
    label: &str,
    manifest: Option<Value>,
    version: Option<&QqVersion>,
    notes: &mut Vec<String>,
) -> Option<Verdict> {
    let Some(manifest) = manifest else {
        notes.push(format!("{label} 不可用"));
        return None;
    };
    let Some(version) = version else {
        notes.push(format!("{label}: 未能读取 QQ 版本"));
        return None;
    };
    let verdict = check(&manifest, version);
    notes.push(format!("{label}: {}", verdict.reason));
    Some(verdict)
}

fn evaluate() -> Verdict {
    let strict = crate::config::require_manifest_pass();
    let version = detect();
    let mut notes: Vec<String> = Vec::new();
    let mut denial: Option<Verdict> = None;

    // Remote first: the copy shipped in the bundle is a fallback, and a
    // release can lag behind the repository.
    let url = manifest_url();
    let label = format!("远程 {url}");
    if let Some(verdict) = judge(&label, fetch_manifest(&url), version.as_ref(), &mut notes) {
        if verdict.allow {
            return verdict;
        }
        denial = Some(verdict);
    }

    if let Some(path) = local_manifest() {
        let label = format!("本地 {}", path.display());
        let manifest = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        if let Some(verdict) = judge(&label, manifest, version.as_ref(), &mut notes) {
            if verdict.allow {
                return verdict;
            }
            denial = denial.or(Some(verdict));
        }
    }

    let summary = if notes.is_empty() {
        "没有可用的清单来源".to_string()
    } else {
        notes.join("；")
    };

    if denial.is_some() {
        return deny(format!("compat: 清单拒绝注入（{summary}）"));
    }
    if strict {
        return deny(format!("compat: 清单校验未通过（{summary}）"));
    }
    permit_warn(format!("compat: 跳过版本校验（{summary}）"))
}

fn entries<'a>(manifest: &'a Value, key: &str) -> &'a [Value] {
    manifest
        .get(key)
        .and_then(|v| v.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[])
}

/// 条目与客户端版本的匹配规则。
///
/// `platform` 缺省时对任何平台生效，用于手写的粗粒度条目。`build` 是唯一键，
/// 带 build 的条目只比 build；不带 build 的条目按 version 覆盖该版本的全部构建。
fn matches(entry: &Value, version: &QqVersion) -> bool {
    if let Some(want) = entry.get("platform").and_then(|v| v.as_str()) {
        if want != version.platform {
            return false;
        }
    }
    if let Some(want) = entry.get("build").and_then(|v| v.as_str()) {
        return version.build.as_deref() == Some(want);
    }
    match entry.get("version").and_then(|v| v.as_str()) {
        Some(want) => want == version.version,
        None => false,
    }
}

fn numeric(version: &str) -> Vec<u64> {
    version
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn version_lt(a: &str, b: &str) -> bool {
    let (a, b) = (numeric(a), numeric(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x < y;
        }
    }
    false
}

pub fn check(manifest: &Value, version: &QqVersion) -> Verdict {
    let shown = version.display();

    for entry in entries(manifest, "knownBadVersions") {
        if matches(entry, version) {
            let reason = entry
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("该版本会破坏注入");
            return deny(format!(
                "compat: QQ {shown} 在 knownBadVersions 中：{reason}"
            ));
        }
    }

    if let Some(min) = manifest.get("minVersion").and_then(|v| v.as_str()) {
        if version_lt(&version.version, min) {
            return deny(format!("compat: QQ {shown} 低于最低支持版本 {min}"));
        }
    }

    let known_good = entries(manifest, "knownGoodVersions")
        .iter()
        .any(|entry| matches(entry, version));

    let policy = manifest.get("policy");
    let allow_unknown = policy
        .and_then(|p| p.get("allowUnknown"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let warn_unknown = policy
        .and_then(|p| p.get("warnUnknown"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if known_good {
        return permit(format!("compat: QQ {shown} 在 knownGoodVersions 中"));
    }
    if !allow_unknown {
        return deny(format!(
            "compat: QQ {shown} 不在 knownGoodVersions 中，且策略不允许未知版本"
        ));
    }
    if warn_unknown {
        return permit_warn(format!("compat: QQ {shown} 未在清单中，按未知版本放行"));
    }
    permit(format!("compat: QQ {shown} 未在清单中，放行"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(version: &str, build: Option<&str>) -> QqVersion {
        vp(version, build, "linux")
    }

    fn vp(version: &str, build: Option<&str>, platform: &str) -> QqVersion {
        QqVersion {
            version: version.to_string(),
            build: build.map(|b| b.to_string()),
            platform: platform.to_string(),
        }
    }

    fn manifest(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn bad_version_is_denied_with_reason() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[{"version":"3.2.36","reason":"hook 崩"}]}"#,
        );
        let verdict = check(&m, &v("3.2.36", None));
        assert!(!verdict.allow);
        assert!(verdict.reason.contains("hook 崩"));
    }

    #[test]
    fn bad_version_with_build_only_matches_that_build() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[{"version":"3.2.36","build":"54395"}]}"#,
        );
        assert!(!check(&m, &v("3.2.36", Some("54395"))).allow);
        assert!(check(&m, &v("3.2.36", Some("54396"))).allow);
    }

    #[test]
    fn build_only_entry_matches_without_version() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[{"build":"54395","reason":"hook 崩"}]}"#,
        );
        assert!(!check(&m, &v("3.2.36", Some("54395"))).allow);
        assert!(!check(&m, &v("3.2.99", Some("54395"))).allow);
        assert!(check(&m, &v("3.2.36", Some("54396"))).allow);
    }

    #[test]
    fn platform_scoped_entry_ignores_other_platform() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[{"platform":"windows","build":"54395"}]}"#,
        );
        assert!(!check(&m, &vp("3.2.36", Some("54395"), "windows")).allow);
        assert!(check(&m, &vp("3.2.36", Some("54395"), "linux")).allow);
    }

    #[test]
    fn entry_without_platform_applies_everywhere() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[{"build":"54395"}]}"#,
        );
        assert!(!check(&m, &vp("3.2.36", Some("54395"), "linux")).allow);
        assert!(!check(&m, &vp("3.2.36", Some("54395"), "windows")).allow);
    }

    #[test]
    fn min_version_rejects_older() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":true},"knownGoodVersions":[],
                "knownBadVersions":[],"minVersion":"3.2.30"}"#,
        );
        assert!(!check(&m, &v("3.2.29", None)).allow);
        assert!(check(&m, &v("3.2.30", None)).allow);
        assert!(check(&m, &v("3.10.0", None)).allow);
    }

    #[test]
    fn unknown_version_follows_policy() {
        let strict = manifest(
            r#"{"policy":{"allowUnknown":false},"knownGoodVersions":[],"knownBadVersions":[]}"#,
        );
        assert!(!check(&strict, &v("3.2.36", None)).allow);

        let warn = manifest(
            r#"{"policy":{"allowUnknown":true,"warnUnknown":true},
                "knownGoodVersions":[],"knownBadVersions":[]}"#,
        );
        let verdict = check(&warn, &v("3.2.36", None));
        assert!(verdict.allow);
        assert!(verdict.warn);
    }

    #[test]
    fn known_good_is_allowed_without_warning() {
        let m = manifest(
            r#"{"policy":{"allowUnknown":false,"warnUnknown":true},
                "knownGoodVersions":[{"version":"3.2.36"}],"knownBadVersions":[]}"#,
        );
        let verdict = check(&m, &v("3.2.36", None));
        assert!(verdict.allow);
        assert!(!verdict.warn);
    }
}
