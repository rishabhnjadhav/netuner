//! Menu strings generated from Net-Merge's internal/i18n (MIT).
pub const LANGUAGES: [(&str, &str); 7] = [("en", "English"), ("zh-CN", "简体中文"), ("zh-TW", "繁體中文"), ("ja", "日本語"), ("fr", "Français"), ("de", "Deutsch"), ("es", "Español")];

const TABLE: &[[&str; 7]] = &[
    ["Merging", "融合中", "融合中", "融合中", "Fusion", "Fusion", "Fusionando"],
    ["Paused", "已暂停", "已暫停", "一時停止中", "Suspendu", "Pausiert", "Pausado"],
    ["Show ISP Names", "显示运营商名称", "顯示電信業者名稱", "プロバイダ名を表示", "Afficher les opérateurs", "Anbieternamen anzeigen", "Mostrar nombres de operador"],
    ["Use All Adapters", "使用全部网卡", "使用全部網卡", "すべてのアダプタを使用", "Utiliser tous les adaptateurs", "Alle Adapter verwenden", "Usar todos los adaptadores"],
    ["Game Mode", "游戏模式", "遊戲模式", "ゲームモード", "Mode jeu", "Spielmodus", "Modo juego"],
    ["Auto-Pause", "自动暂停", "自動暫停", "自動一時停止", "Pause automatique", "Automatische Pause", "Pausa automática"],
    ["Internet Check", "联网检测", "連線偵測", "接続チェック", "Test de connexion", "Internet-Check", "Comprobación de internet"],
    ["Cool Down Phone", "给手机降温", "手機降溫", "スマホの発熱を抑える", "Refroidir le téléphone", "Telefon kühlen", "Enfriar el teléfono"],
    ["Start at Sign-In", "开机自启", "開機自動啟動", "サインイン時に起動", "Démarrer à la connexion", "Bei Anmeldung starten", "Abrir al iniciar sesión"],
    ["Check For Updates", "检查更新", "檢查更新", "アップデートを確認", "Vérifier les mises à jour", "Auf Updates prüfen", "Buscar actualizaciones"],
    ["Language", "语言", "語言", "言語", "Langue", "Sprache", "Idioma"],
    ["Pause Merging", "暂停融合", "暫停融合", "融合を一時停止", "Suspendre la fusion", "Fusion pausieren", "Pausar fusión"],
    ["Start Merging", "开始融合", "開始融合", "融合を開始", "Démarrer la fusion", "Fusion starten", "Iniciar fusión"],
    ["Quit", "退出", "結束", "終了", "Quitter", "Beenden", "Salir"],
    ["Unlimited", "不限制", "不限制", "無制限", "Illimité", "Unbegrenzt", "Sin límite"],
];

pub fn current() -> usize {
    let id = crate::settings::get("lang").unwrap_or_else(|| std::env::var("LANG").unwrap_or_default().replace('_', "-"));
    LANGUAGES.iter().position(|l| id.starts_with(l.0)).unwrap_or(0)
}

/// Looks a menu label up by its English text.
pub fn tr(english: &str) -> String {
    TABLE.iter().find(|row| row[0] == english).map_or(english, |row| row[current()]).to_string()
}
