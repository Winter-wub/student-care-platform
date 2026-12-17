//! A Module's tables left out of "Download all data" (#240), and only of
//! that: they stay in the download of one table and in the nightly Backup.

mod backup_support;

use std::io::Cursor;

use backup_support::nightly::{admin, night};
use calamine::{Reader, Xlsx};
use harpseal::{BuildError, DeploymentConfig, FileStore, Module, ModuleRegistrar};
use harpseal_testing::{Browser, Harness, TestApp};

struct Notes;

impl Module for Notes {
    fn name(&self) -> &'static str {
        "notes"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.migration(
            "0001_notes",
            "CREATE TABLE private_note (id TEXT PRIMARY KEY, body TEXT NOT NULL);
             CREATE TABLE privateer (id TEXT PRIMARY KEY);
             CREATE TABLE public_note (id TEXT PRIMARY KEY);
             INSERT INTO private_note VALUES ('1', 'sealed words');",
        )
        .leave_out_of_download_all("private_");
    }
}

const CONFIG: &str = r#"
name = "Seal Bay University"
default_locale = "th"
utc_offset = "+07:00"

[backup]
schedule = "0 2 * * *"
"#;

async fn boot() -> (Harness, TestApp) {
    let h = Harness::new();
    let config = DeploymentConfig::from_toml(CONFIG).unwrap();
    let d = h.builder().config(config).module(Notes).build().unwrap();
    let app = h.boot(d).await;
    (h, app)
}

async fn sheets(b: &Browser<'_>, path: &str) -> Vec<String> {
    let r = b.get(path).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let book: Xlsx<_> = Xlsx::new(Cursor::new(r.bytes.clone())).unwrap();
    book.sheet_names()
}

#[tokio::test]
async fn download_all_data_leaves_out_the_tables_under_the_prefix() {
    let (h, app) = boot().await;
    let b = admin(&h, &app).await;
    let all = sheets(&b, "/admin/backups/export.xlsx").await;
    assert!(!all.contains(&"private_note".to_string()), "{all:?}");
    assert!(all.contains(&"public_note".to_string()), "{all:?}");
    assert!(all.contains(&"privateer".to_string()), "a prefix: {all:?}");
}

#[tokio::test]
async fn the_table_still_downloads_alone() {
    let (h, app) = boot().await;
    let b = admin(&h, &app).await;
    assert_eq!(
        sheets(&b, "/admin/backups/export/private_note").await,
        ["private_note"]
    );
}

#[tokio::test]
async fn the_backups_page_says_which_tables_are_left_out() {
    let (h, app) = boot().await;
    let b = admin(&h, &app).await;
    let page = b.get("/admin/backups").await.body;
    let row = |table: &str| {
        let from = page.find(&format!("data-table=\"{table}\"")).unwrap();
        page[from..].split("</tr>").next().unwrap().to_string()
    };
    let note = "ไม่รวมใน";
    assert!(
        row("private_note").contains(note),
        "{}",
        row("private_note")
    );
    assert!(!row("public_note").contains(note), "{}", row("public_note"));
}

#[tokio::test]
async fn the_nightly_backup_still_holds_the_table() {
    let (h, app) = boot().await;
    night(&h, &app, 0).await;
    let keys = h.files().keys();
    let manifest = keys
        .iter()
        .find(|k| k.starts_with("backups/") && k.ends_with("manifest.json"))
        .expect("a finished backup");
    let text = String::from_utf8(h.files().get(manifest).await.unwrap().unwrap()).unwrap();
    assert!(text.contains("private_note"), "{text}");
}

struct Everything;

impl Module for Everything {
    fn name(&self) -> &'static str {
        "notes"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.leave_out_of_download_all("");
    }
}

#[test]
fn build_refuses_an_empty_prefix() {
    let h = Harness::new();
    let got = h.builder().module(Everything).build();
    assert!(
        matches!(got, Err(BuildError::EmptyTablePrefix { module: "notes" })),
        "an EmptyTablePrefix"
    );
}
