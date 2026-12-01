//! `staff bootstrap-sql`: the first Administrator as single-use SQL for a
//! D1 Deployment, run here against an in-memory SQLite the way
//! `wrangler d1 execute --file` runs it, one statement after another.

use harpseal::{Deployment, DeploymentConfig, Statement};
use harpseal_cli::{BootstrapArgs, CliError, Command, bootstrap_sql, parse, run};
use harpseal_testing::Harness;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

/// A Deployment without `[roles]`: the database starts without any Role.
fn no_roles(h: &Harness) -> Deployment {
    let toml = "name = \"Seal Bay University (test)\"\ndefault_locale = \"th\"";
    let config = DeploymentConfig::from_toml(toml).unwrap();
    h.builder().config(config).build().unwrap()
}

/// The statements of a bootstrap file: every line that is not a comment.
fn statements(sql: &str) -> Vec<String> {
    sql.lines()
        .filter(|l| !l.starts_with("--") && !l.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// Runs the file as `wrangler d1 execute --file` would: in order, each
/// statement on its own.
async fn apply(h: &Harness, sql: &str) {
    for s in statements(sql) {
        h.db().execute(Statement::new(s.clone())).await.unwrap();
    }
}

async fn count(h: &Harness, sql: &str) -> i64 {
    let rows = h.db().query(Statement::new(sql.to_string())).await.unwrap();
    rows.rows[0][0].as_i64().unwrap()
}

#[tokio::test]
async fn creates_the_first_administrator_who_signs_in_with_the_temporary_password() {
    let h = Harness::new();
    let d = no_roles(&h);
    d.migrate().await.unwrap();
    let a = BootstrapArgs::new("Root@SealBay.example", "unused.sql");
    let b = bootstrap_sql(&d, &a, None).unwrap();
    let temp = b.temporary_password.clone().expect("a generated password");
    let sql = b.sql(&a.email);
    assert!(!sql.contains(&temp), "the file never holds the password");
    assert!(sql.contains("$argon2id$"), "only its hash");
    apply(&h, &sql).await;

    let app = h.boot(d).await;
    assert_eq!(count(&h, "SELECT count(*) FROM staff").await, 1);
    assert_eq!(
        count(
            &h,
            &format!(
                "SELECT count(*) FROM staff WHERE id = '{}' AND email = 'root@sealbay.example' \
                 AND display_name = 'Root' AND must_change_password = 1",
                b.staff_id
            )
        )
        .await,
        1
    );
    let perms = count(
        &h,
        "SELECT count(*) FROM role_permission rp JOIN role r ON r.id = rp.role_id \
         WHERE r.name = 'Administrator'",
    )
    .await;
    assert_eq!(perms as usize, app.deployment().permissions().len());
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM staff_role sr JOIN role r ON r.id = sr.role_id \
             WHERE r.name = 'Administrator'"
        )
        .await,
        1
    );
    for action in ["staff.create", "role.create"] {
        let n = count(
            &h,
            &format!("SELECT count(*) FROM audit_log WHERE action = '{action}'"),
        )
        .await;
        assert_eq!(n, 1, "{action}");
    }
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM audit_log WHERE after LIKE '%argon2%'"
        )
        .await,
        0,
        "no hash in the audit log"
    );

    // The temporary password signs in and must be changed first.
    let r = app.browser().login("root@sealbay.example", &temp).await;
    assert_eq!(r.header("location"), Some("/admin/password"));
}

#[tokio::test]
async fn is_single_use_run_twice_or_after_another_file() {
    let h = Harness::new();
    let d = no_roles(&h);
    d.migrate().await.unwrap();
    let first = BootstrapArgs::new("root@sealbay.example", "unused.sql");
    let sql = bootstrap_sql(&d, &first, None).unwrap().sql(&first.email);
    apply(&h, &sql).await;
    // The same file again, then a new file for someone else: no-ops,
    // without an error.
    apply(&h, &sql).await;
    let other = BootstrapArgs::new("intruder@sealbay.example", "unused.sql");
    let b = bootstrap_sql(&d, &other, Some("a long enough password".into())).unwrap();
    assert_eq!(b.temporary_password, None);
    apply(&h, &b.sql(&other.email)).await;

    let app = h.boot(d).await;
    assert_eq!(count(&h, "SELECT count(*) FROM staff").await, 1);
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM staff WHERE email = 'intruder@sealbay.example'"
        )
        .await,
        0
    );
    assert_eq!(count(&h, "SELECT count(*) FROM role").await, 1);
    assert_eq!(count(&h, "SELECT count(*) FROM staff_role").await, 1);
    assert_eq!(count(&h, "SELECT count(*) FROM audit_log").await, 2);
    let r = app
        .browser()
        .login("intruder@sealbay.example", "a long enough password")
        .await;
    assert_ne!(r.header("location"), Some("/admin"));
}

#[tokio::test]
async fn refused_once_any_staff_exists() {
    let h = Harness::new();
    let d = h.builder().build().unwrap();
    d.migrate().await.unwrap();
    h.create_staff("officer@sealbay.example", "a long enough password", &[])
        .await;
    let a = BootstrapArgs::new("root@sealbay.example", "unused.sql");
    let b = bootstrap_sql(&d, &a, None).unwrap();
    apply(&h, &b.sql(&a.email)).await;

    drop(d);
    assert_eq!(count(&h, "SELECT count(*) FROM staff").await, 1);
    assert_eq!(count(&h, "SELECT count(*) FROM staff_role").await, 0);
    assert_eq!(
        count(
            &h,
            &format!(
                "SELECT count(*) FROM audit_log WHERE target_id = '{}'",
                b.staff_id
            )
        )
        .await,
        0
    );
}

#[tokio::test]
async fn an_administrator_role_from_the_toml_wins() {
    // TEST_CONFIG seeds Administrator with three Permissions only.
    let h = Harness::new();
    let d = h.builder().build().unwrap();
    d.migrate().await.unwrap();
    let a = BootstrapArgs::new("root@sealbay.example", "unused.sql");
    let b = bootstrap_sql(&d, &a, Some("kelp forest at dawn".into())).unwrap();
    apply(&h, &b.sql(&a.email)).await;

    let app = h.boot(d).await;
    assert_eq!(
        count(&h, "SELECT count(*) FROM role WHERE name = 'Administrator'").await,
        1
    );
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM role_permission rp JOIN role r ON r.id = rp.role_id \
             WHERE r.name = 'Administrator'"
        )
        .await,
        3
    );
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM audit_log WHERE action = 'role.create'"
        )
        .await,
        0
    );
    assert_eq!(count(&h, "SELECT count(*) FROM staff_role").await, 1);
    let r = app
        .browser()
        .login("root@sealbay.example", "kelp forest at dawn")
        .await;
    assert_eq!(r.header("location"), Some("/admin"));
}

#[tokio::test]
async fn bad_input_is_refused_before_any_sql() {
    let h = Harness::new();
    let d = h.builder().build().unwrap();
    for (email, password) in [
        ("no-at-sign", None),
        ("root @sealbay.example", None),
        ("root@sealbay.example", Some("short")),
    ] {
        let a = BootstrapArgs::new(email, "unused.sql");
        let err = bootstrap_sql(&d, &a, password.map(str::to_string)).unwrap_err();
        assert!(matches!(err, CliError::Refused(_)), "{email}: {err}");
    }
    let mut tricky = BootstrapArgs::new("o'brien@sealbay.example", "unused.sql");
    tricky.name = Some("O'Brien; DROP TABLE staff; --".into());
    let b = bootstrap_sql(&d, &tricky, None).unwrap();
    d.migrate().await.unwrap();
    apply(&h, &b.sql(&tricky.email)).await;
    drop(d);
    assert_eq!(
        count(
            &h,
            "SELECT count(*) FROM staff WHERE display_name = 'O''Brien; DROP TABLE staff; --' \
             AND email = 'o''brien@sealbay.example'"
        )
        .await,
        1
    );
}

#[test]
fn command_lines() {
    let Command::BootstrapSql(a) = parse(&args(
        "staff bootstrap-sql --email a@b.example --out x.sql --name Ada",
    ))
    .unwrap() else {
        panic!("bootstrap-sql");
    };
    assert_eq!(a.out, std::path::PathBuf::from("x.sql"));
    assert_eq!(a.name.as_deref(), Some("Ada"));
    for line in [
        "staff bootstrap-sql --email a@b.example",
        "staff bootstrap-sql --out x.sql",
        "staff bootstrap-sql --email a@b.example --out x.sql --password hunter2hunter2",
        "staff bootstrap-sql --email a@b.example --out x.sql --admin",
    ] {
        assert!(
            matches!(parse(&args(line)), Err(CliError::Usage(_))),
            "{line}"
        );
    }
}

#[tokio::test]
async fn run_writes_a_new_private_file_and_prints_the_password_once() {
    let h = Harness::new();
    let d = h.builder().build().unwrap();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("harpseal-bootstrap-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("first-admin.sql");
    let cmd = vec![
        "staff".to_string(),
        "bootstrap-sql".into(),
        "--email".into(),
        "root@sealbay.example".into(),
        "--out".into(),
        file.display().to_string(),
    ];
    let mut out = Vec::new();
    run(&d, &cmd, &mut &b""[..], &mut out).await.unwrap();
    let text = String::from_utf8_lossy(&out).to_string();
    assert!(
        text.contains("d1 execute <database> --remote --file"),
        "{text}"
    );
    let temp = text
        .lines()
        .find_map(|l| {
            l.strip_prefix("temporary password (shown once, change it at first sign-in): ")
        })
        .expect("printed once")
        .to_string();
    let sql = std::fs::read_to_string(&file).unwrap();
    assert!(!sql.contains(&temp));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // An existing file is never overwritten.
    let err = run(&d, &cmd, &mut &b""[..], &mut Vec::new())
        .await
        .unwrap_err();
    assert!(matches!(err, CliError::Refused(_)), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), sql);

    // --password-stdin: not temporary, nothing printed but the steps.
    let stdin_file = dir.join("stdin.sql");
    let mut cmd2 = cmd.clone();
    cmd2[5] = stdin_file.display().to_string();
    cmd2.push("--password-stdin".into());
    let mut out = Vec::new();
    run(&d, &cmd2, &mut &b"kelp forest at dawn\n"[..], &mut out)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&out);
    assert!(!text.contains("temporary password"), "{text}");
    assert!(!text.contains("kelp forest"), "{text}");
    let sql2 = std::fs::read_to_string(&stdin_file).unwrap();
    assert!(!sql2.contains("kelp forest"));
    d.migrate().await.unwrap();
    apply(&h, &sql2).await;
    let app = h.boot(d).await;
    let r = app
        .browser()
        .login("root@sealbay.example", "kelp forest at dawn")
        .await;
    assert_eq!(r.header("location"), Some("/admin"));
    std::fs::remove_dir_all(&dir).unwrap();
}
