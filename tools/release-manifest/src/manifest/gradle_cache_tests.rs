//! ADR 19.12.26f §3: the dry-run → publish-maven Gradle cache rules.

use tempfile::TempDir;

use super::Release;
use super::gradle_cache::findings;
use crate::manifest_tests::write;

const LANGUAGES: &str = r#"
[[language]]
id = "java"
registry = "maven"
package = "com.getlingara:lingara-java"
since = "next"

[[language]]
id = "kotlin"
registry = "maven"
package = "com.getlingara:lingara-kotlin"
since = "next"
"#;

const SIGN: &str = r#"      - if: matrix.registry == 'maven'
        name: Sign with an ephemeral key and check the file repository
        env:
          GRADLE_USER_HOME: ${{ runner.temp }}/gradle-${{ matrix.id }}
        run: |
          ./gradlew ":$ID:publishAllPublicationsToStagingRepository"
"#;

const SAVE: &str = r#"      - if: matrix.registry == 'maven'
        uses: actions/cache/save@v4
        with:
          path: |
            ${{ runner.temp }}/gradle-${{ matrix.id }}/wrapper/dists
            ${{ runner.temp }}/gradle-${{ matrix.id }}/caches/modules-2
            !${{ runner.temp }}/gradle-${{ matrix.id }}/caches/modules-2/*.lock
            !${{ runner.temp }}/gradle-${{ matrix.id }}/caches/modules-2/gc.properties
          key: gradle-${{ matrix.id }}-${{ github.run_id }}
"#;

const UPLOAD: &str = r#"      - name: Sign and upload to maven.getlingara.com
        run: |
          for id in java kotlin; do
              GRADLE_USER_HOME="$RUNNER_TEMP/gradle-$id" ./gradlew ":$id:publishAllPublicationsToLingaraRepository"
          done
"#;

const DRY_HOME: &str = "          GRADLE_USER_HOME: ${{ runner.temp }}/gradle-${{ matrix.id }}\n";
const PUBLISH_HOME: &str = "GRADLE_USER_HOME=\"$RUNNER_TEMP/gradle-$id\" ";

fn restore(id: &str) -> String {
    let path = |rest: &str| format!("            ${{{{ runner.temp }}}}/gradle-{id}/{rest}\n");
    let paths = ["wrapper/dists", "caches/modules-2"].map(path).concat();
    let excluded = ["caches/modules-2/*.lock", "caches/modules-2/gc.properties"].map(|r| path(r).replacen("$", "!$", 1)).concat();
    format!(
        "      - uses: actions/cache/restore@v4\n        with:\n          path: |\n{paths}{excluded}          key: gradle-{id}-${{{{ github.run_id }}}}\n"
    )
}

fn dry_run(before: &str, after: &str) -> String {
    format!("jobs:\n  dry-run:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n{before}{SIGN}{after}\n")
}

fn publish(before: &str, after: &str) -> String {
    let setup = "      - uses: actions/setup-java@v4\n        with:\n          distribution: temurin\n";
    format!("  publish-maven:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n{setup}{before}{UPLOAD}{after}")
}

fn restores() -> String {
    restore("java") + &restore("kotlin")
}

/// The §1 + §2 shape: every rule holds.
fn good() -> String {
    dry_run("", SAVE) + &publish(&restores(), "")
}

fn release(key: bool) -> (TempDir, Release) {
    let dir = tempfile::tempdir().unwrap();
    let head = if key { "gradle_cache = true\n" } else { "" };
    write(dir.path(), "languages.toml", &format!("{head}{LANGUAGES}"));
    write(dir.path(), "VERSION", "0.1.0\n");
    let release = Release::load(dir.path()).unwrap();
    (dir, release)
}

fn run(workflow: &str) -> Vec<String> {
    findings(&release(true).1, workflow)
}

/// The 1-based line of the first line containing `needle`.
fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).unwrap() + 1
}

/// The 1-based line of the last line containing `needle`.
fn last_line_of(text: &str, needle: &str) -> usize {
    text.lines().collect::<Vec<_>>().iter().rposition(|l| l.contains(needle)).unwrap() + 1
}

fn at(line: usize) -> String {
    format!(".github/workflows/release.yml:{line}:")
}

#[test]
fn the_adr_shape_passes() {
    assert_eq!(run(&good()), Vec::<String>::new());
}

// 19.12.26f AC2
#[test]
fn a_file_without_the_key_is_unchanged() {
    let bare = format!("jobs:\n  dry-run:\n    steps:\n{SIGN}  publish-maven:\n    steps:\n{UPLOAD}").replace(PUBLISH_HOME, "");
    let (_dir, release) = release(false);
    assert!(!release.gradle_cache);
    assert_eq!(findings(&release, &bare), Vec::<String>::new());
    assert!(!run(&bare).is_empty(), "the same workflow with the key set is refused");
}

// 19.12.26f AC3
#[test]
fn a_publish_without_a_restore_is_refused() {
    for id in ["java", "kotlin"] {
        let workflow = good().replace(&restore(id), "");
        let found = run(&workflow);
        let gradlew = line_of(&workflow, "LingaraRepository");
        assert_eq!(found.len(), 1, "{id}: {found:?}");
        assert!(found[0].starts_with(&at(gradlew)) && found[0].contains(&format!("gradle-{id}-")), "{found:?}");
    }
}

// 19.12.26f AC4
#[test]
fn a_restore_after_gradlew_is_refused() {
    let workflow = dry_run("", SAVE) + &publish(&restore("java"), &restore("kotlin"));
    let found = run(&workflow);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("gradle-kotlin-") && found[0].starts_with(&at(line_of(&workflow, "LingaraRepository"))));
}

// 19.12.26f AC5
#[test]
fn a_publish_job_that_writes_a_cache_is_refused() {
    let writers = [
        "      - uses: actions/cache@v4\n",
        "      - uses: actions/cache/save@v4\n",
        "      - uses: Swatinem/rust-cache@v2\n",
        "      - uses: ruby/setup-ruby@v1\n        with:\n          bundler-cache: true\n",
        "      - uses: actions/setup-node@v4\n        with:\n          cache: npm\n",
    ];
    for step in writers {
        let workflow = good() + "  publish-other:\n    steps:\n" + step;
        let found = run(&workflow);
        let spelled = step.lines().last().unwrap().trim().trim_start_matches("- ");
        assert_eq!(found.len(), 1, "{step}: {found:?}");
        assert!(found[0].starts_with(&at(last_line_of(&workflow, spelled))) && found[0].contains("publish-other"), "{found:?}");
    }
    let quiet = [
        "      - uses: ruby/setup-ruby@v1\n        with:\n          bundler-cache: false\n",
        "      - uses: actions/setup-go@v5\n        with:\n          cache: false\n",
        "      - uses: actions/setup-node@v4\n        with:\n          cache: 'false'\n",
    ];
    for step in quiet {
        assert_eq!(run(&(good() + "  publish-other:\n    steps:\n" + step)), Vec::<String>::new(), "{step}");
    }
}

// 19.12.26f AC6
#[test]
fn a_dry_run_without_the_save_is_refused() {
    let workflow = dry_run("", "") + &publish(&restores(), "");
    let found = run(&workflow);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("dry-run saves no") && found[0].starts_with(&at(line_of(&workflow, "StagingRepository"))));
}

// 19.12.26f AC7
#[test]
fn a_save_before_gradlew_is_refused() {
    let found = run(&(dry_run(SAVE, "") + &publish(&restores(), "")));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("dry-run saves no"), "{found:?}");
}

// 19.12.26f AC8
#[test]
fn a_restore_path_that_drifts_is_refused() {
    let drifted = restore("java").replace("caches/modules-2\n", "caches\n");
    let workflow = dry_run("", SAVE) + &publish(&(drifted + &restore("kotlin")), "");
    let found = run(&workflow);
    let step = line_of(&workflow, "actions/cache/restore@");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with(&at(step)) && found[0].contains("gradle-java-"), "{found:?}");
}

// 19.12.26f AC9
#[test]
fn a_gradlew_outside_its_home_is_refused() {
    let dry = good().replace(DRY_HOME, "");
    let found = run(&dry);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with(&at(line_of(&dry, "StagingRepository"))) && found[0].contains("dry-run's ./gradlew step"));

    let publish = good().replace(PUBLISH_HOME, "");
    let found = run(&publish);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with(&at(line_of(&publish, "LingaraRepository"))) && found[0].contains("publish-maven's ./gradlew"));
}
