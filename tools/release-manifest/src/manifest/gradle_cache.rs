//! ADR 19.12.26f §3: `publish-maven` restores the Gradle homes the same run's
//! `dry-run` saved, and no credentialed `publish-*` job writes a cache.
//!
//! Opt-in by `gradle_cache = true` in `languages.toml`: a file without the key
//! (every consumer that installs this tool from a clients tag) gets no finding.
//! Read as text, like `version::npm_pin_findings`: a job is its two-space
//! `  <name>:` line up to the next line at indent ≤ 2, a step its `      - `
//! line up to the next one. No YAML parser.

use super::{RELEASE_WORKFLOW, Release};

const RESTORE: &str = "actions/cache/restore@";
const SAVE: &str = "actions/cache/save@";
const RUN_ID: &str = "${{ github.run_id }}";
const MATRIX_ID: &str = "${{ matrix.id }}";
const DRY_RUN_KEY: &str = "gradle-${{ matrix.id }}-${{ github.run_id }}";
const DRY_RUN_HOME: &str = "GRADLE_USER_HOME: ${{ runner.temp }}/gradle-${{ matrix.id }}";
const PUBLISH_HOME: &str = "GRADLE_USER_HOME=\"$RUNNER_TEMP/gradle-$id\"";
/// Rule (b)'s explicit writer actions. `actions/cache/restore@` is not one.
const WRITERS: [&str; 3] = ["actions/cache@", "actions/cache/save@", "Swatinem/rust-cache@"];

/// A half-open range of 0-based workflow line indices.
type Span = (usize, usize);

/// Every rule (a)–(d) finding, each naming `release.yml:<line>`.
pub fn findings(release: &Release, workflow: &str) -> Vec<String> {
    if !release.gradle_cache {
        return Vec::new();
    }
    let lines: Vec<&str> = workflow.lines().collect();
    let mut findings = writer_findings(&lines);
    let ids: Vec<&str> = release.languages.iter().filter(|l| l.registry == "maven").map(|l| l.id.as_str()).collect();
    if ids.is_empty() {
        return findings;
    }
    let saved = dry_run_findings(&lines, &mut findings);
    if let Some(job) = job(&lines, "publish-maven") {
        publish_findings(&lines, job, &ids, saved.as_deref(), &mut findings);
    }
    findings
}

/// Rule (c), and the dry-run half of (d)'s home check. Returns the save
/// step's `path:` lines when the save exists, for (d)'s path comparison.
fn dry_run_findings(lines: &[&str], findings: &mut Vec<String>) -> Option<Vec<String>> {
    let Some(job) = job(lines, "dry-run") else {
        findings.push(format!("{RELEASE_WORKFLOW}: no `dry-run` job saves `{DRY_RUN_KEY}` (ADR 19.12.26f §1)"));
        return None;
    };
    let gradlew = gradlew(lines, job);
    let homed = |at: usize| body(lines, step_at(lines, job, at)).any(|(_, l)| l.trim() == DRY_RUN_HOME);
    if let Some(at) = gradlew.filter(|&at| !homed(at)) {
        findings.push(format!(
            "{RELEASE_WORKFLOW}:{}: dry-run's ./gradlew step lacks `{DRY_RUN_HOME}`, so its save archives an empty home (ADR 19.12.26f §1)",
            at + 1
        ));
    }
    let anchor = gradlew.unwrap_or(job.0);
    match cache_steps(lines, job, SAVE, DRY_RUN_KEY).into_iter().find(|s| s.0 > anchor) {
        Some(step) => Some(path_lines(lines, step)),
        None => {
            findings.push(format!(
                "{RELEASE_WORKFLOW}:{}: dry-run saves no `{DRY_RUN_KEY}` cache after its ./gradlew line, so publish-maven has nothing to restore (ADR 19.12.26f §1)",
                anchor + 1
            ));
            None
        }
    }
}

/// Rule (a) per Maven id, (d)'s path comparison where both steps exist, and
/// the publish half of (d)'s home check.
fn publish_findings(lines: &[&str], job: Span, ids: &[&str], saved: Option<&[String]>, findings: &mut Vec<String>) {
    let gradlew = gradlew(lines, job);
    if let Some(at) = gradlew.filter(|&at| !lines[at].contains(PUBLISH_HOME)) {
        findings.push(format!(
            "{RELEASE_WORKFLOW}:{}: publish-maven's ./gradlew line lacks `{PUBLISH_HOME}`, so Gradle ignores the restored home (ADR 19.12.26f §2)",
            at + 1
        ));
    }
    // With no ./gradlew line every step is "before" it; the finding names the job.
    let (anchor, named) = (gradlew.unwrap_or(job.1), gradlew.unwrap_or(job.0) + 1);
    for id in ids {
        let key = format!("gradle-{id}-{RUN_ID}");
        let Some(step) = cache_steps(lines, job, RESTORE, &key).into_iter().find(|s| s.0 < anchor) else {
            findings.push(format!(
                "{RELEASE_WORKFLOW}:{named}: publish-maven restores no `{key}` cache before its ./gradlew line, so {id} downloads Gradle and its dependencies again (ADR 19.12.26f §2)"
            ));
            continue;
        };
        let Some(saved) = saved else { continue };
        let want: Vec<String> = saved.iter().map(|p| p.replace(MATRIX_ID, id)).collect();
        if path_lines(lines, step) != want {
            findings.push(format!(
                "{RELEASE_WORKFLOW}:{}: the `{key}` restore's path: lines differ from dry-run's save with {MATRIX_ID} read as {id}, so it always misses (ADR 19.12.26f §2)",
                step.0 + 1
            ));
        }
    }
}

/// Rule (b): an explicit cache writer spelled in any `publish-*` job.
fn writer_findings(lines: &[&str]) -> Vec<String> {
    let mut findings = Vec::new();
    for (name, job) in publish_jobs(lines) {
        for step in steps(lines, job) {
            let setup = body(lines, step).any(|(_, l)| field(l, "uses").is_some_and(|v| v.contains("/setup-")));
            for (i, line) in body(lines, step) {
                if let Some(spelled) = writer(line, setup) {
                    findings.push(format!(
                        "{RELEASE_WORKFLOW}:{}: `{spelled}` writes a cache in `{name}`, which holds release credentials; a publish job only restores (ADR 19.12.26f §3)",
                        i + 1
                    ));
                }
            }
        }
    }
    findings
}

/// The writer this line spells, if any: a writer action, a `bundler-cache`
/// other than `false`, or (on a `setup-*` step) a `cache` other than `false`.
fn writer(line: &str, setup: bool) -> Option<String> {
    if let Some(v) = field(line, "uses") {
        return WRITERS.iter().any(|w| v.starts_with(w)).then(|| format!("uses: {v}"));
    }
    let keys: &[&str] = if setup { &["bundler-cache", "cache"] } else { &["bundler-cache"] };
    let (key, v) = keys.iter().find_map(|k| Some((*k, field(line, k)?)))?;
    // The scalar without its trailing comment or quotes.
    let v = v.split(" #").next().unwrap_or(v).trim().trim_matches(['"', '\'']);
    (v != "false").then(|| format!("{key}: {v}"))
}

/// The value of `<key>:` on this line (a leading `- ` allowed), trimmed.
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let t = line.trim();
    let t = t.strip_prefix("- ").unwrap_or(t);
    t.strip_prefix(key)?.strip_prefix(':').map(str::trim)
}

fn job(lines: &[&str], name: &str) -> Option<Span> {
    let key = format!("  {name}:");
    let start = lines.iter().position(|l| l.trim_end() == key)?;
    // A non-blank, non-comment line at indent ≤ 2 ends the job before it.
    let ends = |l: &str| {
        let t = l.trim_start();
        !t.is_empty() && !t.starts_with('#') && l.len() - t.len() <= 2
    };
    let end = (start + 1..lines.len()).find(|&i| ends(lines[i])).unwrap_or(lines.len());
    Some((start, end))
}

fn publish_jobs<'a>(lines: &[&'a str]) -> Vec<(&'a str, Span)> {
    let names = lines.iter().filter_map(|l| l.trim_end().strip_prefix("  ")?.strip_suffix(':'));
    names.filter(|n| n.starts_with("publish-") && !n.contains(' ')).filter_map(|n| Some((n, job(lines, n)?))).collect()
}

fn steps(lines: &[&str], job: Span) -> Vec<Span> {
    let starts: Vec<usize> = (job.0..job.1).filter(|&i| lines[i].starts_with("      - ")).collect();
    starts.iter().enumerate().map(|(k, &s)| (s, starts.get(k + 1).copied().unwrap_or(job.1))).collect()
}

/// The step holding line `at`, or that line alone when it is in no step.
fn step_at(lines: &[&str], job: Span, at: usize) -> Span {
    steps(lines, job).into_iter().find(|s| s.0 <= at && at < s.1).unwrap_or((at, at + 1))
}

/// The span's lines that are not comments, with their indices.
fn body<'a>(lines: &'a [&'a str], span: Span) -> impl Iterator<Item = (usize, &'a str)> {
    (span.0..span.1).map(move |i| (i, lines[i])).filter(|(_, l)| !l.trim_start().starts_with('#'))
}

fn gradlew(lines: &[&str], job: Span) -> Option<usize> {
    body(lines, job).find(|(_, l)| l.contains("./gradlew")).map(|(i, _)| i)
}

/// The job's steps that use `action` with exactly `key: <key>`.
fn cache_steps(lines: &[&str], job: Span, action: &str, key: &str) -> Vec<Span> {
    let uses = |s: Span| body(lines, s).any(|(_, l)| field(l, "uses").is_some_and(|v| v.starts_with(action)));
    let keyed = |s: Span| body(lines, s).any(|(_, l)| field(l, "key") == Some(key));
    steps(lines, job).into_iter().filter(|&s| uses(s) && keyed(s)).collect()
}

/// The step's `path:` entries: an inline value, or the block lines indented
/// deeper than `path:`, each trimmed.
fn path_lines(lines: &[&str], step: Span) -> Vec<String> {
    let Some((at, v)) = body(lines, step).find_map(|(i, l)| Some((i, field(l, "path")?))) else {
        return Vec::new();
    };
    if !v.is_empty() && v != "|" {
        return vec![v.to_string()];
    }
    let indent = lines[at].len() - lines[at].trim_start().len();
    let deeper = |l: &&str| l.trim().is_empty() || l.len() - l.trim_start().len() > indent;
    let block = lines[at + 1..step.1].iter().copied().take_while(deeper);
    block.map(|l| l.trim()).filter(|l| !l.is_empty()).map(str::to_string).collect()
}
