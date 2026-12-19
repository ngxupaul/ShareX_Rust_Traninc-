// Schema from TRANINC ShareX.HistoryLib/Managers/HistoryManagerSQLite.cs.
// Seed independently of History::append so a matching writer/reader bug cannot hide a regression.
use rusqlite::Connection;
use sharex_history::History;

#[test]
fn traninc_csharp_history() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("traninc-history-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("History.db");
    let db = Connection::open(&path)?;
    db.execute_batch(
        r#"CREATE TABLE IF NOT EXISTS History (
    Id INTEGER PRIMARY KEY AUTOINCREMENT,
    FileName TEXT,
    FilePath TEXT,
    DateTime TEXT,
    Type TEXT,
    Host TEXT,
    URL TEXT,
    ThumbnailURL TEXT,
    DeletionURL TEXT,
    ShortenedURL TEXT,
    Tags TEXT
);
INSERT INTO History (Id, FileName, FilePath, DateTime, Type, Tags)
VALUES (42, 'Ảnh.png', 'C:\Ảnh.png', '2026-12-14T12:30:00.1234567+07:00', 'Image',
        '{"WindowTitle":"Kiểm thử","Extra":null}');
INSERT INTO History (Id, DateTime, Type, URL)
VALUES (51, '2026-12-14T05:30:00.0000000Z', 'Text', 'https://example.org/');"#,
    )?;
    drop(db);

    let history = History::open(&path)?;
    let mut rows = history.load()?;
    rows.sort_by_key(|row| row.id);
    assert_eq!(rows.len(), 2);
    let image = &rows[0];
    assert_eq!(image.id, 42);
    assert_eq!(image.file_name, "Ảnh.png");
    assert_eq!(image.file_path, r"C:\Ảnh.png");
    assert_eq!(image.window_title(), Some("Kiểm thử"));
    assert_eq!(image.tags.get("Extra"), Some(&None));
    assert_eq!(
        sharex_history::format_date(&image.date_time.unwrap()),
        "2026-12-14T12:30:00.1234567+07:00"
    );
    assert_eq!(rows[1].url, "https://example.org/");
    assert!(rows[1].tags.is_empty());
    assert!(rows[1].file_path.is_empty());
    assert_eq!(
        rows[1].date_time.unwrap().timestamp(),
        image.date_time.unwrap().timestamp()
    );
    drop(history);
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}
