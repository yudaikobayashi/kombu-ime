// User dictionaries: the same file the engine reads (user_dictionary.db).

use crate::proto::user_dictionary::{
    UserDictionary, UserDictionaryStorage, user_dictionary::Entry,
};
use prost::Message;
use std::path::{Path, PathBuf};

pub fn file() -> PathBuf {
    // For testing without touching the real dictionary.
    if let Ok(dir) = std::env::var("KOMBU_DICT_DIR") {
        return PathBuf::from(dir).join("user_dictionary.db");
    }
    crate::ipc::profile_dir().join("user_dictionary.db")
}

pub fn load() -> UserDictionaryStorage {
    std::fs::read(file())
        .ok()
        .and_then(|b| UserDictionaryStorage::decode(b.as_slice()).ok())
        .unwrap_or_default()
}

// Writes to a temporary file and renames it over the old one, as the engine
// does, then asks the engine to reload.
pub fn save(storage: &UserDictionaryStorage) -> Result<(), String> {
    let path = file();
    let tmp = path.with_extension("db.tmp");
    std::fs::write(&tmp, storage.encode_to_vec()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    let _ = crate::ipc::command(crate::proto::commands::input::CommandType::Reload);
    Ok(())
}

pub fn new_id() -> u64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    t | 1
}

pub fn new_dictionary(name: &str) -> UserDictionary {
    UserDictionary {
        id: Some(new_id()),
        name: Some(name.to_string()),
        entries: Vec::new(),
    }
}

// Part of speech: (value, Japanese name, English name). The Japanese names
// are the ones used in exported files.
pub const POS: &[(i32, &str, &str)] = &[
    (1, "名詞", "Noun"),
    (4, "固有名詞", "Proper noun"),
    (5, "人名", "Personal name"),
    (6, "姓", "Family name"),
    (7, "名", "First name"),
    (8, "組織", "Organization"),
    (9, "地名", "Place name"),
    (10, "名詞サ変", "Noun (suru)"),
    (11, "名詞形動", "Noun (na)"),
    (12, "数", "Number"),
    (13, "アルファベット", "Alphabet"),
    (14, "記号", "Symbol"),
    (15, "顔文字", "Emoticon"),
    (2, "短縮よみ", "Abbreviation"),
    (3, "サジェストのみ", "Suggestion only"),
    (16, "副詞", "Adverb"),
    (17, "連体詞", "Adnominal"),
    (18, "接続詞", "Conjunction"),
    (19, "感動詞", "Interjection"),
    (20, "接頭語", "Prefix"),
    (21, "助数詞", "Counter"),
    (22, "接尾一般", "Suffix"),
    (23, "接尾人名", "Name suffix"),
    (24, "接尾地名", "Place suffix"),
    (25, "動詞ワ行五段", "Verb (wa, godan)"),
    (26, "動詞カ行五段", "Verb (ka, godan)"),
    (27, "動詞サ行五段", "Verb (sa, godan)"),
    (28, "動詞タ行五段", "Verb (ta, godan)"),
    (29, "動詞ナ行五段", "Verb (na, godan)"),
    (30, "動詞マ行五段", "Verb (ma, godan)"),
    (31, "動詞ラ行五段", "Verb (ra, godan)"),
    (32, "動詞ガ行五段", "Verb (ga, godan)"),
    (33, "動詞バ行五段", "Verb (ba, godan)"),
    (34, "動詞ハ行四段", "Verb (ha, yodan)"),
    (35, "動詞一段", "Verb (ichidan)"),
    (36, "動詞カ変", "Verb (kuru)"),
    (37, "動詞サ変", "Verb (suru)"),
    (38, "動詞ザ変", "Verb (zuru)"),
    (39, "動詞ラ変", "Verb (ra-hen)"),
    (40, "形容詞", "Adjective"),
    (41, "終助詞", "Final particle"),
    (42, "句読点", "Punctuation"),
    (43, "独立語", "Independent word"),
    (44, "抑制単語", "Suppressed word"),
];

pub fn pos_name(pos: i32, ja: bool) -> &'static str {
    POS.iter()
        .find(|p| p.0 == pos)
        .map(|p| if ja { p.1 } else { p.2 })
        .unwrap_or("")
}

fn pos_from_name(name: &str) -> i32 {
    let name = name.trim();
    POS.iter()
        .find(|p| p.1 == name || p.2.eq_ignore_ascii_case(name))
        .map(|p| p.0)
        // MS-IME and ATOK use a few other names.
        .unwrap_or(match name {
            "さ変名詞" | "サ変名詞" => 10,
            "形容動詞" => 11,
            "人名(姓)" | "姓名" => 5,
            "短縮読み" => 2,
            _ => 1,
        })
}

// Reads a tab separated word list: reading, word, part of speech, comment.
// Handles Mozc, MS-IME and ATOK text exports (UTF-8, UTF-16 or Shift_JIS).
pub fn import(path: &Path) -> Result<Vec<Entry>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        encoding_rs::UTF_16LE.decode(&bytes).0.into_owned()
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        encoding_rs::UTF_16BE.decode(&bytes).0.into_owned()
    } else if let Ok(s) = std::str::from_utf8(&bytes) {
        s.trim_start_matches('\u{feff}').to_string()
    } else {
        encoding_rs::SHIFT_JIS.decode(&bytes).0.into_owned()
    };
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('!') || line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 || f[0].is_empty() || f[1].is_empty() {
            continue;
        }
        out.push(Entry {
            key: Some(f[0].to_string()),
            value: Some(f[1].to_string()),
            pos: Some(f.get(2).map(|p| pos_from_name(p)).unwrap_or(1)),
            comment: f.get(3).filter(|c| !c.is_empty()).map(|c| c.to_string()),
            locale: None,
        });
    }
    Ok(out)
}

pub fn export(path: &Path, dict: &UserDictionary) -> Result<(), String> {
    let mut s = String::new();
    for e in &dict.entries {
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            e.key(),
            e.value(),
            pos_name(e.pos.unwrap_or(1), true),
            e.comment()
        ));
    }
    std::fs::write(path, s).map_err(|e| e.to_string())
}

pub fn hiragana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

pub fn is_kana(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ'))
}
