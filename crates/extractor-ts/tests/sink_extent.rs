//! Sink sites carry the end of their whole call, so a candidate flow can be
//! anchored on the arguments that receive data.
#![cfg(unix)]

use appintel_extractor_ts::extract;
use std::fs;

const SOURCE: &str = r#"import { drizzle } from "drizzle-orm/node-postgres";
import { pgTable } from "drizzle-orm/pg-core";
const users = pgTable("users", {});
const db = drizzle(process.env.DATABASE_URL);
export async function save(email: string) {
  await db.insert(users)
    .values({ email })
    .returning();
  await fetch("https://api.example.test/v1", { method: "POST", body: email });
}
"#;

#[test]
fn orm_and_outbound_sites_record_the_end_of_their_call_chain() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"drizzle-orm":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("store.ts"), SOURCE).unwrap();
    let extraction = extract(root, "r", &[]).unwrap();
    let mut sites: Vec<(String, &str)> = extraction
        .facts
        .iter()
        .filter(|f| f.attrs.contains_key("call_end"))
        .map(|f| {
            let end = f.attrs["call_end"].as_u64().unwrap() as usize;
            (
                serde_json::to_value(&f.key).unwrap()["class"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                &SOURCE[f.unit.start_byte..end],
            )
        })
        .collect();
    sites.sort();
    assert_eq!(
        sites,
        [
            (
                "orm_site".to_owned(),
                "db.insert(users)\n    .values({ email })\n    .returning()"
            ),
            (
                "outbound_call".to_owned(),
                r#"fetch("https://api.example.test/v1", { method: "POST", body: email })"#
            ),
        ]
    );
}
