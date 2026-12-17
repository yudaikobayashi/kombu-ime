// Japanese and English UI text. Strings are written in English in the code
// and looked up here for Japanese.

use crate::proto::config::Config;

pub fn os_is_japanese() -> bool {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    (id & 0x3ff) == 0x11
}

pub fn is_japanese(config: Option<&Config>) -> bool {
    // For testing: KOMBU_LANG=ja or en.
    if let Ok(l) = std::env::var("KOMBU_LANG") {
        return l == "ja";
    }
    match config.and_then(|c| c.kombu_ui_language) {
        Some(1) => true,
        Some(2) => false,
        _ => os_is_japanese(),
    }
}

pub fn t(ja: bool, en: &'static str) -> &'static str {
    if !ja {
        return en;
    }
    match en {
        "Kombu IME Settings" => "Kombu IME の設定",
        "General" => "全般",
        "Suggestions" => "予測",
        "Dictionary" => "辞書",
        "Keys" => "キー",
        "About" => "情報",
        "OK" => "OK",
        "Cancel" => "キャンセル",
        "Apply" => "適用",
        "Close" => "閉じる",
        "Input" => "入力",
        "Input method" => "入力方式",
        "Always start in Japanese" => "常に日本語で始める",
        "Convert at punctuation" => "句読点で変換する",
        "Romaji" => "ローマ字",
        "Kana" => "かな",
        "Punctuation" => "句読点",
        "Symbols" => "記号",
        "Follow input mode" => "入力モードに従う",
        "Half width" => "半角",
        "Letter, symbol and space width" => "英数字・記号・スペースの幅",
        "Display" => "表示",
        "Language" => "表示言語",
        "Input mode indicator" => "入力モードの表示",
        "Off" => "オフ",
        "Text" => "文字",
        "Icon" => "アイコン",
        "Display time" => "表示時間",
        "Preview the top suggestion" => "1番の候補を薄く表示",
        "Show in Japanese" => "日本語のときに表示",
        "Show in English" => "英数のときに表示",
        "Always" => "常に表示",
        "Opacity" => "不透明度",
        "Candidate list" => "変換候補",
        "More columns when needed" => "入りきらないときは横に並べる",
        "One column" => "縦1列",
        "Color" => "色",
        "Automatic" => "自動",
        "Black" => "黒",
        "Gray" => "灰色",
        "Blue" => "青",
        "Green" => "緑",
        "Orange" => "オレンジ",
        "Follow Windows" => "Windows に合わせる",
        "Number of suggestions" => "候補の数",
        "Suggest from the first character" => "1文字目から予測する",
        "Candidate window" => "候補ウィンドウ",
        "Vertical" => "縦",
        "Horizontal" => "横",
        "Learning" => "学習",
        "Learn from what I type" => "入力した言葉を学習する",
        "Suggest words from the dictionary" => "辞書の言葉を予測に出す",
        "Clear history" => "履歴を消去",
        "Clear suggestion data" => "予測の学習を消去",
        "History cleared." => "履歴を消去しました。",
        "Suggestion data cleared." => "予測の学習を消去しました。",
        "AI" => "AI",
        "Use the language model" => "言語モデルを使う",
        "Use text before the cursor as context" => "カーソルの前の文を文脈に使う",
        "Model status" => "モデルの状態",
        "Model" => "モデル",
        "Built-in (Sarashina2.2 0.5B)" => "標準 (Sarashina2.2 0.5B)",
        "Choose a GGUF file…" => "GGUF ファイルを選ぶ…",
        "Device" => "計算に使う装置",
        "Use the CPU only" => "CPU だけを使う",
        "Running" => "動作中",
        "Stopped" => "停止中",
        "Key style" => "キー設定",
        "Henkan turns Japanese on, Muhenkan turns it off" => "変換キーで日本語入力オン、無変換キーでオフ",
        "Version" => "バージョン",
        "Licenses" => "ライセンス",
        "Show full text" => "全文を表示",
        "Hide full text" => "全文を隠す",
        "New" => "新規",
        "More" => "その他",
        "Rename" => "名前を変更",
        "Delete dictionary" => "辞書を削除",
        "Import" => "インポート",
        "Export" => "エクスポート",
        "Reading" => "読み",
        "Word" => "単語",
        "Part of speech" => "品詞",
        "Comment" => "コメント",
        "Add word" => "単語を追加",
        "No dictionary yet." => "辞書はまだありません。",
        "Name" => "名前",
        "My words" => "ユーザー辞書",
        "Imported" => "件をインポートしました",
        "Add Word" => "単語登録",
        "Add" => "登録",
        "Edit dictionary" => "辞書を編集",
        "Enter the word and its reading." => "単語と読みを入れてください。",
        "Delete" => "削除",
        "Error" => "エラー",
        "Conversion engine is not responding. Please restart this application." => {
            "変換エンジンが応答しません。アプリを再起動してください。"
        }
        "Connecting to an incompatible conversion engine. Please restart your computer." => {
            "互換性のない変換エンジンに接続しています。PC を再起動してください。"
        }
        "Conversion engine has been upgraded. Please restart this application." => {
            "変換エンジンが更新されました。アプリを再起動してください。"
        }
        "Conversion engine stopped unexpectedly. Restarting the engine..." => {
            "変換エンジンが予期せず停止しました。再起動しています。"
        }
        "Cannot start conversion engine. Please restart your computer." => {
            "変換エンジンを起動できません。PC を再起動してください。"
        }
        "Candidate window has been upgraded. Please restart this application." => {
            "候補ウィンドウが更新されました。アプリを再起動してください。"
        }
        "Cannot start candidate window. Please restart your computer." => {
            "候補ウィンドウを起動できません。PC を再起動してください。"
        }
        _ => en,
    }
}
