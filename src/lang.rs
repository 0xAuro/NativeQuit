//! Static UI strings for every language the game ships, plus language detection
//! through the game's own localization state.
//!
//! The game exposes its current language through `LOCALIZATION::GET_CURRENT_LANGUAGE`,
//! which returns the joaat hash of the language code (`joaat("es")` for Spanish).
//! Legacy small integer ids are accepted as well so older/other port builds still map
//! onto the same table. The resolved language is stored in an atomic so the render
//! path can pick strings every frame without locking.

use std::sync::atomic::{AtomicU8, Ordering};

/// Native hash of `LOCALIZATION::GET_CURRENT_LANGUAGE` in the build 1.0.2.1 map.
pub const GET_CURRENT_LANGUAGE_HASH: u64 = 0x397C_A033_246E_825A;

/// Stored when no language has been detected and none is pinned in `NativeQuit.ini`.
const UNKNOWN: u8 = u8::MAX;

/// Languages available in the game, matching the shipped localization set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lang {
    En = 0,
    Fr = 1,
    De = 2,
    It = 3,
    Es = 4,
    Pt = 5,
    Pl = 6,
    Ru = 7,
    Ko = 8,
    Ja = 9,
    Zh = 10,
    Tr = 11,
    ZhTw = 12,
}

impl Lang {
    /// Short code used in `NativeQuit.ini` and in logs.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::It => "it",
            Lang::Es => "es",
            Lang::Pt => "pt",
            Lang::Pl => "pl",
            Lang::Ru => "ru",
            Lang::Ko => "ko",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
            Lang::Tr => "tr",
            Lang::ZhTw => "zh-tw",
        }
    }

    /// Stable tag of this language, used to notice that the label the game already
    /// drew belongs to another language.
    pub fn index(self) -> u8 {
        self as u8
    }

    fn from_index(raw: u8) -> Option<Lang> {
        match raw {
            0 => Some(Lang::En),
            1 => Some(Lang::Fr),
            2 => Some(Lang::De),
            3 => Some(Lang::It),
            4 => Some(Lang::Es),
            5 => Some(Lang::Pt),
            6 => Some(Lang::Pl),
            7 => Some(Lang::Ru),
            8 => Some(Lang::Ko),
            9 => Some(Lang::Ja),
            10 => Some(Lang::Zh),
            11 => Some(Lang::Tr),
            12 => Some(Lang::ZhTw),
            _ => None,
        }
    }

    /// Accepts a short code (`ru`), a locale (`ru-ru`), or an English name
    /// (`russian`), as written in `NativeQuit.ini`.
    pub fn parse(raw: &str) -> Option<Lang> {
        let token = raw.trim().to_ascii_lowercase();
        if token.is_empty() || token == "auto" {
            return None;
        }
        LANG_CODES
            .iter()
            .find_map(|(lang, codes)| codes.iter().any(|code| *code == token).then_some(*lang))
    }

    /// Joins two standalone sentences with locale-appropriate sentence punctuation,
    /// avoiding duplicate periods when either input already ends with `.` or `。`.
    pub fn join_sentences(self, first: &str, second: &str) -> String {
        let a = first.trim().trim_end_matches(['.', '。']);
        let b = second.trim().trim_end_matches(['.', '。']);
        let (sep, end) = match self {
            Lang::Zh | Lang::ZhTw | Lang::Ja => ("。", "。"),
            _ => (". ", "."),
        };
        match (a.is_empty(), b.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("{a}{end}"),
            (true, false) => format!("{b}{end}"),
            (false, false) => format!("{a}{sep}{b}{end}"),
        }
    }

    /// Formats the "Requested by" attribution line with locale-appropriate punctuation.
    pub fn format_requesters(self, names: &[&str]) -> String {
        let prefix = table(self).requested_by;
        let (colon, sep) = match self {
            Lang::Zh | Lang::ZhTw | Lang::Ja => ("：", "、"),
            _ => (": ", ", "),
        };
        format!("{prefix}{colon}{}", names.join(sep))
    }
}

/// RAGE `joaat32` over the lowercased bytes of `text`. This is the form the game
/// hashes language codes with: `LOCALIZATION::GET_CURRENT_LANGUAGE` returns
/// `joaat("ru")` = `0xCF07_9985` on a Russian client, which is the anchor the
/// tests below keep honest.
pub fn joaat(text: &str) -> u32 {
    let mut hash: u32 = 0;
    for byte in text.bytes() {
        hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash = hash.wrapping_add(hash << 15);
    hash
}

/// Language codes each language answers to, both as reported by the game and as
/// written by players in `NativeQuit.ini`.
const LANG_CODES: [(Lang, &[&str]); 13] = [
    (
        Lang::En,
        &[
            "en", "en-us", "en-gb", "en_us", "en_gb", "american", "english",
        ],
    ),
    (Lang::Fr, &["fr", "fr-fr", "fr_fr", "french"]),
    (Lang::De, &["de", "de-de", "de_de", "german"]),
    (Lang::It, &["it", "it-it", "it_it", "italian"]),
    (
        Lang::Es,
        &[
            "es", "es-es", "es_es", "es-mx", "es_mx", "es-419", "mx", "mex", "spanish", "mexican",
        ],
    ),
    (
        Lang::Pt,
        &[
            "pt",
            "pt-br",
            "pt_br",
            "pt-pt",
            "br",
            "portuguese",
            "brazilian",
        ],
    ),
    (Lang::Pl, &["pl", "pl-pl", "pl_pl", "polish"]),
    (Lang::Ru, &["ru", "ru-ru", "ru_ru", "russian"]),
    (Lang::Ko, &["ko", "ko-kr", "ko_kr", "kr", "korean"]),
    (Lang::Ja, &["ja", "ja-jp", "ja_jp", "jp", "japanese"]),
    (
        Lang::Zh,
        &[
            "zh",
            "zh-cn",
            "zh_cn",
            "zh-hans",
            "chs",
            "cn",
            "chinese",
            "chinesesimp",
        ],
    ),
    (
        Lang::ZhTw,
        &[
            "zh-tw",
            "zh_tw",
            "zh-hant",
            "zh-hk",
            "zh_hk",
            "cht",
            "tw",
            "hk",
            "chinesetrad",
        ],
    ),
    (Lang::Tr, &["tr", "tr-tr", "tr_tr", "turkish"]),
];

/// Legacy small language ids, kept as a fallback for hosts that return them.
const LEGACY_RAGE_LANG_IDS: [Lang; 13] = [
    Lang::En,
    Lang::Fr,
    Lang::De,
    Lang::It,
    Lang::Es,
    Lang::Pt,
    Lang::Pl,
    Lang::Ru,
    Lang::Ko,
    Lang::ZhTw,
    Lang::Ja,
    Lang::Es,
    Lang::Zh,
];

/// Maps the value returned by `LOCALIZATION::GET_CURRENT_LANGUAGE` onto a [`Lang`].
pub fn from_native_id(raw: u32) -> Option<Lang> {
    if raw < LEGACY_RAGE_LANG_IDS.len() as u32 {
        return Some(LEGACY_RAGE_LANG_IDS[raw as usize]);
    }
    LANG_CODES
        .iter()
        .find_map(|(lang, codes)| codes.iter().any(|code| raw == joaat(code)).then_some(*lang))
}

/// One language's worth of static UI strings. Placeholders such as `{latest}` are
/// substituted by [`fill`]; every table must carry the same placeholder set as English.
pub struct Strings {
    pub pause_label: &'static str,
    pub modal_title: &'static str,
    /// Heading on the confirmation sub-modal after choosing Quit Without Saving.
    pub confirm_unsaved_title: &'static str,
    pub modal_body: &'static str,
    pub yes: &'static str,
    pub no: &'static str,
    /// Panel body when `save_before_quit` is on, in place of `modal_body`.
    pub save_body: &'static str,
    /// Full-screen alert body when offering both Save and Quit and Quit Without Saving.
    pub save_alert_body: &'static str,
    pub save_and_quit: &'static str,
    pub quit_without_saving: &'static str,
    pub cancel: &'static str,
    /// Heading shown while auto-saving before exit.
    pub exiting_title: &'static str,
    pub saving: &'static str,
    /// Shown over the game when it could not be saved and therefore stays open.
    pub save_failed_title: &'static str,
    pub save_failed_body: &'static str,
    pub mod_update_title: &'static str,
    pub feature_alert_title: &'static str,
    pub feature_save_line1: &'static str,
    pub feature_save_line2: &'static str,
    pub feature_save_ini_line2: &'static str,
    pub feature_random_bg_line1: &'static str,
    pub feature_random_bg_line2: &'static str,
    pub feature_random_bg_ini_line2: &'static str,
    pub feature_bg_pool_line1: &'static str,
    pub feature_bg_pool_line2: &'static str,
    pub feature_bg_pool_ini_line2: &'static str,
    pub vise_required_title: &'static str,
    pub vise_recommended_title: &'static str,
    pub mod_line1: &'static str,
    pub mod_line2: &'static str,
    pub mod_hint: &'static str,
    pub vise_min_line1: &'static str,
    pub vise_min_line2: &'static str,
    pub vise_min_hint: &'static str,
    pub vise_rec_line1: &'static str,
    pub vise_rec_line2: &'static str,
    pub vise_rec_hint: &'static str,
    /// Caption on the alert card, `{seconds}` substituted.
    pub toast_timer: &'static str,
    /// Prefix of the alert card requester line, followed by `: names`.
    pub requested_by: &'static str,
}

const EN: Strings = Strings {
    pause_label: "Quit Game",
    modal_title: "EXIT GAME?",
    confirm_unsaved_title: "QUIT WITHOUT SAVING?",
    modal_body: "Any progress you haven't saved will be lost.",
    yes: "YES",
    no: "NO",
    save_body: "The game will trigger an auto-save first before exiting.",
    save_alert_body: "Save your progress before exiting, or quit without saving.",
    save_and_quit: "SAVE AND QUIT",
    quit_without_saving: "QUIT WITHOUT SAVING",
    cancel: "CANCEL",
    exiting_title: "EXITING GAME",
    saving: "Saving game and then exiting...",
    save_failed_title: "UNABLE TO SAVE",
    save_failed_body: "Auto-save isn't available right now. Select Quit Game again and choose Quit Without Saving to exit.",
    mod_update_title: "NativeQuit Update",
    feature_alert_title: "New in NativeQuit",
    feature_save_line1: "Save and Quit is now enabled by default",
    feature_save_line2: "You can disable it at any time in VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Set save_before_quit = false in NativeQuit.ini for classic quit",
    feature_random_bg_line1: "Randomized exit backgrounds are now live.",
    feature_random_bg_line2: "You can disable it at any time in VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Set alert_background_random = false in NativeQuit.ini to pick a static one (1-20).",
    feature_bg_pool_line1: "Named backgrounds, randomizer toggles & live preview are now live.",
    feature_bg_pool_line2: "Customize your rotation in VISE Plugins -> Native Quit -> Backgrounds.",
    feature_bg_pool_ini_line2: "Set alert_background_pool in NativeQuit.ini to pick which backgrounds rotate.",
    vise_required_title: "VISE Update Required",
    vise_recommended_title: "VISE Update Recommended",
    mod_line1: "v{latest} available (installed: v{current})",
    mod_line2: "Download the latest release on GitHub",
    mod_hint: "v{latest} is out (you have v{current}). Download from github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "Installed VISE v{installed} is below minimum v{target}",
    vise_min_line2: "Update VISE to avoid bugs (warn_outdated_vise = false hides)",
    vise_min_hint: "Installed VISE v{installed} is below minimum v{target}. Update VISE to avoid bugs. Set warn_outdated_vise = false in NativeQuit.ini to hide.",
    vise_rec_line1: "Installed VISE v{installed} (recommended: v{target})",
    vise_rec_line2: "Update VISE for new features & fixes (warn_outdated_vise = false hides)",
    vise_rec_hint: "Installed VISE v{installed} is below recommended v{target}. Update VISE for new features and fixes. Set warn_outdated_vise = false in NativeQuit.ini to hide.",
    toast_timer: "(hiding alert in {seconds}s)",
    requested_by: "Requested by",
};

const FR: Strings = Strings {
    pause_label: "Quitter le jeu",
    modal_title: "QUITTER LE JEU ?",
    confirm_unsaved_title: "QUITTER SANS SAUVEGARDER ?",
    modal_body: "Toute progression non sauvegardée sera perdue.",
    yes: "OUI",
    no: "NON",
    save_body: "Le jeu lancera d'abord une sauvegarde automatique avant de quitter.",
    save_alert_body: "Sauvegardez votre progression avant de quitter, ou quittez sans sauvegarder.",
    save_and_quit: "SAUVEGARDER ET QUITTER",
    quit_without_saving: "QUITTER SANS SAUVEGARDER",
    cancel: "ANNULER",
    exiting_title: "FERMETURE DU JEU",
    saving: "Sauvegarde du jeu avant la fermeture...",
    save_failed_title: "SAUVEGARDE IMPOSSIBLE",
    save_failed_body: "La sauvegarde automatique n'est pas disponible pour le moment. Sélectionnez à nouveau Quitter le jeu, puis Quitter sans sauvegarder pour quitter.",
    mod_update_title: "Mise à jour de NativeQuit",
    feature_alert_title: "Nouveau dans NativeQuit",
    feature_save_line1: "Sauvegarder et quitter est activé par défaut",
    feature_save_line2: "Désactivez-le à tout moment dans VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Mettez save_before_quit = false dans NativeQuit.ini pour le mode classique",
    feature_random_bg_line1: "Les arrière-plans de sortie aléatoires sont disponibles.",
    feature_random_bg_line2: "Désactivez-les à tout moment dans VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Mettez alert_background_random = false dans NativeQuit.ini pour en fixer un (1-20).",
    feature_bg_pool_line1: "Arrière-plans nommés, filtres de rotation et aperçu en direct disponibles.",
    feature_bg_pool_line2: "Personnalisez la rotation dans VISE Plugins -> Native Quit -> Arrière-plans.",
    feature_bg_pool_ini_line2: "Définissez alert_background_pool dans NativeQuit.ini pour choisir les fonds inclus.",
    vise_required_title: "Mise à jour de VISE requise",
    vise_recommended_title: "Mise à jour de VISE recommandée",
    mod_line1: "v{latest} disponible (installée : v{current})",
    mod_line2: "Téléchargez la dernière version sur GitHub",
    mod_hint: "v{latest} est sortie (vous avez v{current}). Téléchargement sur github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "VISE v{installed} installé est inférieur au minimum v{target}",
    vise_min_line2: "Mettez à jour VISE pour éviter les bugs (warn_outdated_vise = false masque)",
    vise_min_hint: "VISE v{installed} installé est inférieur au minimum v{target}. Mettez à jour VISE pour éviter les bugs. Définissez warn_outdated_vise = false dans NativeQuit.ini pour masquer.",
    vise_rec_line1: "VISE v{installed} installé (recommandé : v{target})",
    vise_rec_line2: "Mettez à jour VISE pour les nouveautés et correctifs (warn_outdated_vise = false masque)",
    vise_rec_hint: "VISE v{installed} installé est inférieur à la version recommandée v{target}. Mettez à jour VISE pour les nouveautés et correctifs. Définissez warn_outdated_vise = false dans NativeQuit.ini pour masquer.",
    toast_timer: "(masquer dans {seconds} s)",
    requested_by: "Demandé par",
};

const DE: Strings = Strings {
    pause_label: "Spiel beenden",
    modal_title: "SPIEL BEENDEN?",
    confirm_unsaved_title: "OHNE SPEICHERN BEENDEN?",
    modal_body: "Nicht gespeicherter Fortschritt geht verloren.",
    yes: "JA",
    no: "NEIN",
    save_body: "Das Spiel löst vor dem Beenden zuerst eine automatische Speicherung aus.",
    save_alert_body: "Speichere deinen Fortschritt vor dem Beenden oder beende ohne zu speichern.",
    save_and_quit: "SPEICHERN UND BEENDEN",
    quit_without_saving: "OHNE SPEICHERN BEENDEN",
    cancel: "ABBRECHEN",
    exiting_title: "SPIEL WIRD BEENDET",
    saving: "Spiel wird gespeichert und anschließend beendet...",
    save_failed_title: "SPEICHERN NICHT MÖGLICH",
    save_failed_body: "Die automatische Speicherung ist derzeit nicht verfügbar. Wähle erneut Spiel beenden und dann Ohne Speichern beenden, um zu beenden.",
    mod_update_title: "NativeQuit-Update",
    feature_alert_title: "Neu in NativeQuit",
    feature_save_line1: "Speichern und Beenden ist jetzt standardmäßig aktiv",
    feature_save_line2: "Jederzeit deaktivierbar unter VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Setze save_before_quit = false in NativeQuit.ini für klassisches Beenden",
    feature_random_bg_line1: "Zufällige Beenden-Hintergründe sind jetzt live.",
    feature_random_bg_line2: "Jederzeit deaktivierbar unter VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Setze alert_background_random = false in NativeQuit.ini für ein festes Bild (1-20).",
    feature_bg_pool_line1: "Benannte Hintergründe, Auswahl-Schalter und Live-Vorschau sind da.",
    feature_bg_pool_line2: "Wähle deine Rotation unter VISE Plugins -> Native Quit -> Hintergründe.",
    feature_bg_pool_ini_line2: "Setze alert_background_pool in NativeQuit.ini, um die Zufallsauswahl zu filtern.",
    vise_required_title: "VISE-Update erforderlich",
    vise_recommended_title: "VISE-Update empfohlen",
    mod_line1: "v{latest} verfügbar (installiert: v{current})",
    mod_line2: "Neueste Version auf GitHub herunterladen",
    mod_hint: "v{latest} ist erschienen (installiert: v{current}). Download auf github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "Installiertes VISE v{installed} ist älter als das Minimum v{target}",
    vise_min_line2: "VISE aktualisieren, um Fehler zu vermeiden (warn_outdated_vise = false blendet aus)",
    vise_min_hint: "Installiertes VISE v{installed} ist älter als das Minimum v{target}. VISE aktualisieren, um Fehler zu vermeiden. Setze warn_outdated_vise = false in NativeQuit.ini, um auszublenden.",
    vise_rec_line1: "Installiertes VISE v{installed} (empfohlen: v{target})",
    vise_rec_line2: "VISE für neue Funktionen & Korrekturen aktualisieren (warn_outdated_vise = false blendet aus)",
    vise_rec_hint: "Installiertes VISE v{installed} ist älter als die empfohlene Version v{target}. VISE für neue Funktionen und Korrekturen aktualisieren. Setze warn_outdated_vise = false in NativeQuit.ini, um auszublenden.",
    toast_timer: "(Ausblenden in {seconds} s)",
    requested_by: "Angefordert von",
};

const IT: Strings = Strings {
    pause_label: "Esci dal gioco",
    modal_title: "ESCI DAL GIOCO?",
    confirm_unsaved_title: "USCIRE SENZA SALVARE?",
    modal_body: "I progressi non salvati andranno persi.",
    yes: "SÌ",
    no: "NO",
    save_body: "Il gioco avvierà prima un salvataggio automatico prima di uscire.",
    save_alert_body: "Salva i progressi prima di uscire o esci senza salvare.",
    save_and_quit: "SALVA ED ESCI",
    quit_without_saving: "ESCI SENZA SALVARE",
    cancel: "ANNULLA",
    exiting_title: "USCITA DAL GIOCO",
    saving: "Salvataggio del gioco prima dell'uscita...",
    save_failed_title: "IMPOSSIBILE SALVARE",
    save_failed_body: "Il salvataggio automatico non è disponibile al momento. Seleziona di nuovo Esci dal gioco e scegli Esci senza salvare per uscire.",
    mod_update_title: "Aggiornamento di NativeQuit",
    feature_alert_title: "Novità in NativeQuit",
    feature_save_line1: "Salva ed esci è ora attivo per impostazione predefinita",
    feature_save_line2: "Puoi disattivarlo in qualsiasi momento in VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Imposta save_before_quit = false in NativeQuit.ini per l'uscita classica",
    feature_random_bg_line1: "Gli sfondi di uscita casuali sono ora attivi.",
    feature_random_bg_line2: "Puoi disattivarli in qualsiasi momento in VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Imposta alert_background_random = false in NativeQuit.ini per fissarne uno (1-20).",
    feature_bg_pool_line1: "Sfondi con nome, filtri di rotazione e anteprima dal vivo disponibili.",
    feature_bg_pool_line2: "Personalizza la rotazione in VISE Plugins -> Native Quit -> Sfondi.",
    feature_bg_pool_ini_line2: "Imposta alert_background_pool in NativeQuit.ini per scegliere gli sfondi inclusi.",
    vise_required_title: "Aggiornamento di VISE necessario",
    vise_recommended_title: "Aggiornamento di VISE consigliato",
    mod_line1: "v{latest} disponibile (installata: v{current})",
    mod_line2: "Scarica l'ultima versione su GitHub",
    mod_hint: "v{latest} è disponibile (hai v{current}). Scaricala da github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "VISE v{installed} installato è inferiore al minimo v{target}",
    vise_min_line2: "Aggiorna VISE per evitare bug (warn_outdated_vise = false nasconde)",
    vise_min_hint: "VISE v{installed} installato è inferiore al minimo v{target}. Aggiorna VISE per evitare bug. Imposta warn_outdated_vise = false in NativeQuit.ini per nascondere.",
    vise_rec_line1: "VISE v{installed} installato (consigliata: v{target})",
    vise_rec_line2: "Aggiorna VISE per nuove funzioni e correzioni (warn_outdated_vise = false nasconde)",
    vise_rec_hint: "VISE v{installed} installato è inferiore alla versione consigliata v{target}. Aggiorna VISE per nuove funzioni e correzioni. Imposta warn_outdated_vise = false in NativeQuit.ini per nascondere.",
    toast_timer: "(nascondi tra {seconds} s)",
    requested_by: "Richiesto da",
};

const ES: Strings = Strings {
    pause_label: "Salir del juego",
    modal_title: "¿SALIR DEL JUEGO?",
    confirm_unsaved_title: "¿SALIR SIN GUARDAR?",
    modal_body: "Se perderá el progreso que no hayas guardado.",
    yes: "SÍ",
    no: "NO",
    save_body: "El juego activará primero un guardado automático antes de salir.",
    save_alert_body: "Guarda tu progreso antes de salir o sal sin guardar.",
    save_and_quit: "GUARDAR Y SALIR",
    quit_without_saving: "SALIR SIN GUARDAR",
    cancel: "CANCELAR",
    exiting_title: "SALIENDO DEL JUEGO",
    saving: "Guardando la partida antes de salir...",
    save_failed_title: "NO SE PUDO GUARDAR",
    save_failed_body: "El guardado automático no está disponible en este momento. Selecciona de nuevo Salir del juego y elige Salir sin guardar para salir.",
    mod_update_title: "Actualización de NativeQuit",
    feature_alert_title: "Nuevo en NativeQuit",
    feature_save_line1: "Guardar y salir ahora está activado por defecto",
    feature_save_line2: "Puedes desactivarlo en cualquier momento en VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Pon save_before_quit = false en NativeQuit.ini para salir de forma clásica",
    feature_random_bg_line1: "Los fondos de salida aleatorios ya están disponibles.",
    feature_random_bg_line2: "Puedes desactivarlos en cualquier momento en VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Pon alert_background_random = false en NativeQuit.ini para elegir uno fijo (1-20).",
    feature_bg_pool_line1: "Fondos con nombre, filtros de rotación y vista previa ya disponibles.",
    feature_bg_pool_line2: "Personaliza la rotación en VISE Plugins -> Native Quit -> Fondos.",
    feature_bg_pool_ini_line2: "Configura alert_background_pool en NativeQuit.ini para elegir qué fondos rotan.",
    vise_required_title: "Actualización de VISE necesaria",
    vise_recommended_title: "Actualización de VISE recomendada",
    mod_line1: "v{latest} disponible (instalada: v{current})",
    mod_line2: "Descarga la última versión en GitHub",
    mod_hint: "v{latest} ya salió (tienes v{current}). Descárgala en github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "VISE v{installed} instalado es anterior al mínimo v{target}",
    vise_min_line2: "Actualiza VISE para evitar errores (warn_outdated_vise = false oculta)",
    vise_min_hint: "VISE v{installed} instalado es anterior al mínimo v{target}. Actualiza VISE para evitar errores. Pon warn_outdated_vise = false en NativeQuit.ini para ocultarlo.",
    vise_rec_line1: "VISE v{installed} instalado (recomendada: v{target})",
    vise_rec_line2: "Actualiza VISE para nuevas funciones y correcciones (warn_outdated_vise = false oculta)",
    vise_rec_hint: "VISE v{installed} instalado es anterior a la versión recomendada v{target}. Actualiza VISE para nuevas funciones y correcciones. Pon warn_outdated_vise = false en NativeQuit.ini para ocultarlo.",
    toast_timer: "(ocultar en {seconds} s)",
    requested_by: "Solicitado por",
};

const PT: Strings = Strings {
    pause_label: "Sair do jogo",
    modal_title: "SAIR DO JOGO?",
    confirm_unsaved_title: "SAIR SEM SALVAR?",
    modal_body: "O progresso não salvo será perdido.",
    yes: "SIM",
    no: "NÃO",
    save_body: "O jogo fará um salvamento automático primeiro antes de sair.",
    save_alert_body: "Salve seu progresso antes de sair ou saia sem salvar.",
    save_and_quit: "SALVAR E SAIR",
    quit_without_saving: "SAIR SEM SALVAR",
    cancel: "CANCELAR",
    exiting_title: "SAINDO DO JOGO",
    saving: "Salvando o jogo antes de sair...",
    save_failed_title: "NÃO FOI POSSÍVEL SALVAR",
    save_failed_body: "O salvamento automático não está disponível no momento. Selecione Sair do jogo novamente e escolha Sair sem salvar para sair.",
    mod_update_title: "Atualização do NativeQuit",
    feature_alert_title: "Novidade no NativeQuit",
    feature_save_line1: "Salvar e sair agora está ativado por padrão",
    feature_save_line2: "Você pode desativar a qualquer momento em VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Defina save_before_quit = false em NativeQuit.ini para sair no modo clássico",
    feature_random_bg_line1: "Fundos de saída aleatórios já estão disponíveis.",
    feature_random_bg_line2: "Você pode desativar a qualquer momento em VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Defina alert_background_random = false em NativeQuit.ini para escolher um fixo (1-20).",
    feature_bg_pool_line1: "Fundos nomeados, filtros da rotação e prévia ao vivo já disponíveis.",
    feature_bg_pool_line2: "Personalize sua rotação em VISE Plugins -> Native Quit -> Fundos.",
    feature_bg_pool_ini_line2: "Defina alert_background_pool em NativeQuit.ini para escolher quais fundos alternam.",
    vise_required_title: "Atualização do VISE necessária",
    vise_recommended_title: "Atualização do VISE recomendada",
    mod_line1: "v{latest} disponível (instalada: v{current})",
    mod_line2: "Baixe a versão mais recente no GitHub",
    mod_hint: "v{latest} já saiu (você tem v{current}). Baixe em github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "O VISE v{installed} instalado é anterior ao mínimo v{target}",
    vise_min_line2: "Atualize o VISE para evitar erros (warn_outdated_vise = false oculta)",
    vise_min_hint: "O VISE v{installed} instalado é anterior ao mínimo v{target}. Atualize o VISE para evitar erros. Defina warn_outdated_vise = false em NativeQuit.ini para ocultar.",
    vise_rec_line1: "O VISE v{installed} instalado (recomendada: v{target})",
    vise_rec_line2: "Atualize o VISE para novos recursos e correções (warn_outdated_vise = false oculta)",
    vise_rec_hint: "O VISE v{installed} instalado é anterior à versão recomendada v{target}. Atualize o VISE para novos recursos e correções. Defina warn_outdated_vise = false em NativeQuit.ini para ocultar.",
    toast_timer: "(ocultar em {seconds} s)",
    requested_by: "Solicitado por",
};

const PL: Strings = Strings {
    pause_label: "Wyjdź z gry",
    modal_title: "WYJDŹ Z GRY?",
    confirm_unsaved_title: "WYJŚĆ BEZ ZAPISYWANIA?",
    modal_body: "Niezapisane postępy zostaną utracone.",
    yes: "TAK",
    no: "NIE",
    save_body: "Gra uruchomi najpierw automatyczny zapis przed wyjściem.",
    save_alert_body: "Zapisz postępy przed wyjściem lub wyjdź bez zapisywania.",
    save_and_quit: "ZAPISZ I WYJDŹ",
    quit_without_saving: "WYJDŹ BEZ ZAPISYWANIA",
    cancel: "ANULUJ",
    exiting_title: "WYCHODZENIE Z GRY",
    saving: "Zapisywanie gry przed wyjściem...",
    save_failed_title: "NIE MOŻNA ZAPISAĆ",
    save_failed_body: "Automatyczny zapis jest teraz niedostępny. Wybierz ponownie Wyjdź z gry, a następnie Wyjdź bez zapisywania, aby wyjść.",
    mod_update_title: "Aktualizacja NativeQuit",
    feature_alert_title: "Nowość w NativeQuit",
    feature_save_line1: "Zapisz i wyjdź jest teraz domyślnie włączone",
    feature_save_line2: "Możesz to wyłączyć w dowolnym momencie w VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Ustaw save_before_quit = false w NativeQuit.ini dla klasycznego wyjścia",
    feature_random_bg_line1: "Losowe tła ekranu wyjścia są już dostępne.",
    feature_random_bg_line2: "Możesz je wyłączyć w dowolnym momencie w VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Ustaw alert_background_random = false w NativeQuit.ini, aby wybrać stałe tło (1-20).",
    feature_bg_pool_line1: "Nazwane tła, przełączniki rotacji i podgląd na żywo są już dostępne.",
    feature_bg_pool_line2: "Dostosuj rotację w VISE Plugins -> Native Quit -> Tła.",
    feature_bg_pool_ini_line2: "Ustaw alert_background_pool w NativeQuit.ini, aby wybrać losowane tła.",
    vise_required_title: "Wymagana aktualizacja VISE",
    vise_recommended_title: "Zalecana aktualizacja VISE",
    mod_line1: "Dostępna v{latest} (zainstalowano: v{current})",
    mod_line2: "Pobierz najnowsze wydanie na GitHubie",
    mod_hint: "Wyszła v{latest} (masz v{current}). Pobierz z github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "Zainstalowany VISE v{installed} jest starszy niż minimalny v{target}",
    vise_min_line2: "Zaktualizuj VISE, aby uniknąć błędów (warn_outdated_vise = false ukrywa)",
    vise_min_hint: "Zainstalowany VISE v{installed} jest starszy niż minimalny v{target}. Zaktualizuj VISE, aby uniknąć błędów. Ustaw warn_outdated_vise = false w NativeQuit.ini, aby ukryć.",
    vise_rec_line1: "Zainstalowany VISE v{installed} (zalecany: v{target})",
    vise_rec_line2: "Zaktualizuj VISE dla nowych funkcji i poprawek (warn_outdated_vise = false ukrywa)",
    vise_rec_hint: "Zainstalowany VISE v{installed} jest starszy niż zalecany v{target}. Zaktualizuj VISE dla nowych funkcji i poprawek. Ustaw warn_outdated_vise = false w NativeQuit.ini, aby ukryć.",
    toast_timer: "(ukrycie za {seconds} s)",
    requested_by: "Żądane przez",
};

const RU: Strings = Strings {
    pause_label: "Выйти из игры",
    modal_title: "ВЫЙТИ ИЗ ИГРЫ?",
    confirm_unsaved_title: "ВЫЙТИ БЕЗ СОХРАНЕНИЯ?",
    modal_body: "Несохранённый прогресс будет утерян.",
    yes: "ДА",
    no: "НЕТ",
    save_body: "Перед выходом игра сначала выполнит автосохранение.",
    save_alert_body: "Сохраните прогресс перед выходом или выйдите без сохранения.",
    save_and_quit: "СОХРАНИТЬ И ВЫЙТИ",
    quit_without_saving: "ВЫЙТИ БЕЗ СОХРАНЕНИЯ",
    cancel: "ОТМЕНА",
    exiting_title: "ВЫХОД ИЗ ИГРЫ",
    saving: "Сохранение игры перед выходом...",
    save_failed_title: "НЕ УДАЛОСЬ СОХРАНИТЬ",
    save_failed_body: "Автосохранение сейчас недоступно. Снова выберите «Выйти из игры», затем «Выйти без сохранения», чтобы выйти.",
    mod_update_title: "Обновление NativeQuit",
    feature_alert_title: "Новое в NativeQuit",
    feature_save_line1: "«Сохранить и выйти» теперь включено по умолчанию",
    feature_save_line2: "Эту функцию можно отключить в любой момент в VISE Plugins -> Native Quit.",
    feature_save_ini_line2: "Укажите save_before_quit = false в NativeQuit.ini для обычного выхода",
    feature_random_bg_line1: "Случайные фоны экрана выхода уже доступны.",
    feature_random_bg_line2: "Их можно отключить в любой момент в VISE Plugins -> Native Quit.",
    feature_random_bg_ini_line2: "Укажите alert_background_random = false в NativeQuit.ini, чтобы выбрать один (1-20).",
    feature_bg_pool_line1: "Названия фонов, выбор ротации и предпросмотр уже доступны.",
    feature_bg_pool_line2: "Настройте список в VISE Plugins -> Native Quit -> Фоны.",
    feature_bg_pool_ini_line2: "Задайте alert_background_pool в NativeQuit.ini для выбора фонов.",
    vise_required_title: "Нужно обновление VISE",
    vise_recommended_title: "Рекомендуется обновление VISE",
    mod_line1: "Доступна v{latest} (установлена v{current})",
    mod_line2: "Скачайте последний выпуск на GitHub",
    mod_hint: "Вышла v{latest} (у вас v{current}). Скачайте на github.com/0xAuro/NativeQuit/releases",
    vise_min_line1: "Установлен VISE v{installed} — ниже минимального v{target}",
    vise_min_line2: "Обновите VISE, чтобы избежать ошибок (warn_outdated_vise = false скрывает)",
    vise_min_hint: "VISE v{installed} ниже минимального v{target}. Обновите VISE, чтобы избежать ошибок (скрыть: warn_outdated_vise = false).",
    vise_rec_line1: "Установлен VISE v{installed} (рекомендуется v{target})",
    vise_rec_line2: "Обновите VISE ради новых возможностей и исправлений (warn_outdated_vise = false скрывает)",
    vise_rec_hint: "VISE v{installed} ниже рекомендуемого v{target}. Обновите VISE ради новых функций и исправлений (скрыть: warn_outdated_vise = false).",
    toast_timer: "(скрытие через {seconds} с)",
    requested_by: "Запросили",
};

const KO: Strings = Strings {
    pause_label: "게임 종료",
    modal_title: "게임을 종료하시겠습니까?",
    confirm_unsaved_title: "저장하지 않고 종료할까요?",
    modal_body: "저장하지 않은 진행 상황은 사라집니다.",
    yes: "예",
    no: "아니요",
    save_body: "종료하기 전에 먼저 자동 저장을 실행합니다.",
    save_alert_body: "종료하기 전에 진행 상황을 저장하거나 저장하지 않고 종료할 수 있습니다.",
    save_and_quit: "저장하고 종료",
    quit_without_saving: "저장하지 않고 종료",
    cancel: "취소",
    exiting_title: "게임 종료 중",
    saving: "게임을 저장한 후 종료하는 중...",
    save_failed_title: "저장할 수 없음",
    save_failed_body: "현재 자동 저장을 사용할 수 없습니다. 종료하려면 게임 종료를 다시 선택한 다음 저장하지 않고 종료를 선택하세요.",
    mod_update_title: "NativeQuit 업데이트",
    feature_alert_title: "NativeQuit 새 기능",
    feature_save_line1: "저장하고 종료 기능이 이제 기본으로 켜져 있습니다",
    feature_save_line2: "언제든지 VISE Plugins -> Native Quit에서 끌 수 있습니다.",
    feature_save_ini_line2: "기존 종료 방식을 쓰려면 NativeQuit.ini에서 save_before_quit = false로 설정하세요",
    feature_random_bg_line1: "종료 화면 무작위 배경이 적용되었습니다.",
    feature_random_bg_line2: "언제든지 VISE Plugins -> Native Quit에서 끌 수 있습니다.",
    feature_random_bg_ini_line2: "고정 배경(1-20)을 쓰려면 NativeQuit.ini에서 alert_background_random = false로 설정하세요.",
    feature_bg_pool_line1: "배경 이름, 무작위 목록 토글 및 실시간 미리보기가 추가되었습니다.",
    feature_bg_pool_line2: "VISE Plugins -> Native Quit -> 배경에서 원하는 배경만 선택하세요.",
    feature_bg_pool_ini_line2: "NativeQuit.ini의 alert_background_pool로 순환할 배경을 지정할 수 있습니다.",
    vise_required_title: "VISE 업데이트 필요",
    vise_recommended_title: "VISE 업데이트 권장",
    mod_line1: "v{latest} 버전 사용 가능 (설치됨: v{current})",
    mod_line2: "GitHub에서 최신 릴리스를 다운로드하세요",
    mod_hint: "v{latest}가 나왔습니다 (설치 버전 v{current}). github.com/0xAuro/NativeQuit/releases에서 다운로드",
    vise_min_line1: "설치된 VISE v{installed}이 최소 버전 v{target}보다 낮습니다",
    vise_min_line2: "오류를 피하려면 VISE를 업데이트하세요 (warn_outdated_vise = false 숨김)",
    vise_min_hint: "설치된 VISE v{installed}이 최소 버전 v{target}보다 낮습니다. 오류를 피하려면 VISE를 업데이트하세요. 숨기려면 NativeQuit.ini에서 warn_outdated_vise = false로 설정하세요.",
    vise_rec_line1: "설치된 VISE v{installed} (권장: v{target})",
    vise_rec_line2: "새 기능과 수정 사항을 위해 VISE를 업데이트하세요 (warn_outdated_vise = false 숨김)",
    vise_rec_hint: "설치된 VISE v{installed}이 권장 버전 v{target}보다 낮습니다. 새 기능과 수정 사항을 위해 VISE를 업데이트하세요. 숨기려면 NativeQuit.ini에서 warn_outdated_vise = false로 설정하세요.",
    toast_timer: "{seconds}초 후 숨김",
    requested_by: "요청한 모드",
};

const JA: Strings = Strings {
    pause_label: "ゲームを終了",
    modal_title: "ゲームを終了しますか?",
    confirm_unsaved_title: "セーブせずに終了しますか?",
    modal_body: "保存していない進行状況は失われます。",
    yes: "はい",
    no: "いいえ",
    save_body: "終了する前にまずオートセーブを実行します。",
    save_alert_body: "終了する前に進行状況をセーブするか、セーブせずに終了できます。",
    save_and_quit: "セーブして終了",
    quit_without_saving: "セーブせずに終了",
    cancel: "キャンセル",
    exiting_title: "ゲームを終了中",
    saving: "ゲームをセーブしてから終了しています...",
    save_failed_title: "セーブできません",
    save_failed_body: "現在オートセーブは利用できません。終了するには、もう一度「ゲームを終了」を選び、「セーブせずに終了」を選択してください。",
    mod_update_title: "NativeQuit の更新",
    feature_alert_title: "NativeQuit の新機能",
    feature_save_line1: "「セーブして終了」がデフォルトで有効になりました",
    feature_save_line2: "VISE Plugins -> Native Quit からいつでもオフにできます。",
    feature_save_ini_line2: "従来の終了に戻すには NativeQuit.ini で save_before_quit = false を設定",
    feature_random_bg_line1: "終了画面のランダム背景が利用可能になりました。",
    feature_random_bg_line2: "VISE Plugins -> Native Quit からいつでもオフにできます。",
    feature_random_bg_ini_line2: "固定背景(1-20)を使うには NativeQuit.ini で alert_background_random = false を設定してください。",
    feature_bg_pool_line1: "背景の名称表示・ランダム候補の個別切替・プレビューに対応しました。",
    feature_bg_pool_line2: "VISE Plugins -> Native Quit -> 背景 から候補をカスタマイズできます。",
    feature_bg_pool_ini_line2: "NativeQuit.ini の alert_background_pool でローテーション対象を指定できます。",
    vise_required_title: "VISE の更新が必要",
    vise_recommended_title: "VISE の更新推奨",
    mod_line1: "v{latest} が入手可能です (インストール済み: v{current})",
    mod_line2: "GitHub で最新リリースをダウンロード",
    mod_hint: "v{latest} が公開されました (インストール済み: v{current})。github.com/0xAuro/NativeQuit/releases からダウンロード",
    vise_min_line1: "インストール済み VISE v{installed} は最低要件 v{target} 未満です",
    vise_min_line2: "不具合を防ぐため VISE を更新してください (warn_outdated_vise = false で非表示)",
    vise_min_hint: "インストール済み VISE v{installed} は最低要件 v{target} 未満です。不具合を防ぐため VISE を更新してください。非表示にするには NativeQuit.ini で warn_outdated_vise = false にしてください。",
    vise_rec_line1: "インストール済み VISE v{installed} (推奨: v{target})",
    vise_rec_line2: "新機能と修正のため VISE を更新してください (warn_outdated_vise = false で非表示)",
    vise_rec_hint: "インストール済み VISE v{installed} は推奨 v{target} 未満です。新機能と修正のため VISE を更新してください。非表示にするには NativeQuit.ini で warn_outdated_vise = false にしてください。",
    toast_timer: "{seconds}秒後に非表示",
    requested_by: "要求元",
};

const ZH: Strings = Strings {
    pause_label: "退出游戏",
    modal_title: "要退出游戏吗？",
    confirm_unsaved_title: "不保存直接退出吗？",
    modal_body: "未保存的进度将会丢失。",
    yes: "是",
    no: "否",
    save_body: "退出前游戏将先自动保存进度。",
    save_alert_body: "退出前可先保存进度，或不保存直接退出。",
    save_and_quit: "保存并退出",
    quit_without_saving: "不保存直接退出",
    cancel: "取消",
    exiting_title: "正在退出游戏",
    saving: "正在保存游戏并退出...",
    save_failed_title: "无法保存",
    save_failed_body: "当前无法自动保存。如需退出，请再次选择“退出游戏”，然后选择“不保存直接退出”。",
    mod_update_title: "NativeQuit 更新",
    feature_alert_title: "NativeQuit 新功能",
    feature_save_line1: "“保存并退出”现已默认开启",
    feature_save_line2: "可随时在 VISE Plugins -> Native Quit 中关闭。",
    feature_save_ini_line2: "在 NativeQuit.ini 中设置 save_before_quit = false 可切回经典退出",
    feature_random_bg_line1: "退出界面随机背景现已启用。",
    feature_random_bg_line2: "可随时在 VISE Plugins -> Native Quit 中关闭。",
    feature_random_bg_ini_line2: "在 NativeQuit.ini 中设置 alert_background_random = false 可固定背景（1-20）。",
    feature_bg_pool_line1: "背景命名、随机池开关与实时预览现已上线。",
    feature_bg_pool_line2: "前往 VISE Plugins -> Native Quit -> 背景 自定义轮换列表。",
    feature_bg_pool_ini_line2: "可在 NativeQuit.ini 中通过 alert_background_pool 指定参与随机的背景。",
    vise_required_title: "需要更新 VISE",
    vise_recommended_title: "建议更新 VISE",
    mod_line1: "发现新版本 v{latest}（当前版本：v{current}）",
    mod_line2: "请前往 GitHub 下载最新版本",
    mod_hint: "v{latest} 已发布（当前为 v{current}）。请前往 github.com/0xAuro/NativeQuit/releases 下载",
    vise_min_line1: "当前 VISE v{installed} 低于最低要求 v{target}",
    vise_min_line2: "请更新 VISE 以避免故障（warn_outdated_vise = false 可隐藏）",
    vise_min_hint: "当前 VISE v{installed} 低于最低要求 v{target}。请更新 VISE 以避免故障。在 NativeQuit.ini 中设置 warn_outdated_vise = false 可隐藏提示。",
    vise_rec_line1: "当前 VISE v{installed}（建议版本：v{target}）",
    vise_rec_line2: "更新 VISE 可获取新功能与修复（warn_outdated_vise = false 可隐藏）",
    vise_rec_hint: "当前 VISE v{installed} 低于建议版本 v{target}。更新 VISE 可获取新功能与修复。在 NativeQuit.ini 中设置 warn_outdated_vise = false 可隐藏提示。",
    toast_timer: "（{seconds} 秒后隐藏）",
    requested_by: "请求插件",
};

const ZH_TW: Strings = Strings {
    pause_label: "結束遊戲",
    modal_title: "要結束遊戲嗎？",
    confirm_unsaved_title: "不儲存直接結束嗎？",
    modal_body: "任何未儲存的進度將會遺失。",
    yes: "是",
    no: "否",
    save_body: "遊戲將先執行一次自動儲存，然後結束。",
    save_alert_body: "結束前可先儲存進度，或不儲存直接結束。",
    save_and_quit: "儲存並結束",
    quit_without_saving: "不儲存直接結束",
    cancel: "取消",
    exiting_title: "正在結束遊戲",
    saving: "正在儲存遊戲並結束...",
    save_failed_title: "無法儲存",
    save_failed_body: "目前無法進行自動儲存。如需結束，請再次選擇「結束遊戲」，然後選擇「不儲存直接結束」。",
    mod_update_title: "NativeQuit 更新",
    feature_alert_title: "NativeQuit 新功能",
    feature_save_line1: "「儲存並結束」現已預設開啟",
    feature_save_line2: "可隨時在 VISE Plugins -> Native Quit 中關閉。",
    feature_save_ini_line2: "在 NativeQuit.ini 中設定 save_before_quit = false 可切回經典結束",
    feature_random_bg_line1: "結束畫面隨機背景現已上線。",
    feature_random_bg_line2: "可隨時在 VISE Plugins -> Native Quit 中關閉。",
    feature_random_bg_ini_line2: "在 NativeQuit.ini 中設定 alert_background_random = false 可固定背景（1-20）。",
    feature_bg_pool_line1: "背景命名、隨機池開關與即時預覽現已上線。",
    feature_bg_pool_line2: "前往 VISE Plugins -> Native Quit -> 背景 自訂輪換清單。",
    feature_bg_pool_ini_line2: "可在 NativeQuit.ini 中透過 alert_background_pool 指定參與隨機的背景。",
    vise_required_title: "需要更新 VISE",
    vise_recommended_title: "建議更新 VISE",
    mod_line1: "已有 v{latest}（目前安裝：v{current}）",
    mod_line2: "請至 GitHub 下載最新版本",
    mod_hint: "v{latest} 已發布（目前為 v{current}）。請至 github.com/0xAuro/NativeQuit/releases 下載",
    vise_min_line1: "已安裝的 VISE v{installed} 低於最低需求 v{target}",
    vise_min_line2: "請更新 VISE 以避免錯誤（warn_outdated_vise = false 可隱藏）",
    vise_min_hint: "已安裝的 VISE v{installed} 低於最低需求 v{target}。請更新 VISE 以避免錯誤。如需隱藏提示，請在 NativeQuit.ini 中設定 warn_outdated_vise = false。",
    vise_rec_line1: "已安裝的 VISE v{installed}（建議：v{target}）",
    vise_rec_line2: "更新 VISE 以取得新功能與修正（warn_outdated_vise = false 可隱藏）",
    vise_rec_hint: "已安裝的 VISE v{installed} 低於建議版本 v{target}。更新 VISE 以取得新功能與修正。如需隱藏提示，請在 NativeQuit.ini 中設定 warn_outdated_vise = false。",
    toast_timer: "（{seconds} 秒後隱藏）",
    requested_by: "請求者",
};

const TR: Strings = Strings {
    pause_label: "Oyundan çık",
    modal_title: "OYUNDAN ÇIKILSIN MI?",
    confirm_unsaved_title: "KAYDETMEDEN ÇIKILSIN MI?",
    modal_body: "Kaydedilmemiş ilerleme kaybolacak.",
    yes: "EVET",
    no: "HAYIR",
    save_body: "Oyun çıkmadan önce ilk olarak otomatik kayıt başlatacak.",
    save_alert_body: "Çıkmadan önce ilerlemeni kaydet veya kaydetmeden çık.",
    save_and_quit: "KAYDET VE ÇIK",
    quit_without_saving: "KAYDETMEDEN ÇIK",
    cancel: "İPTAL",
    exiting_title: "OYUNDAN ÇIKILIYOR",
    saving: "Oyun kaydedilip çıkılıyor...",
    save_failed_title: "KAYDEDİLEMİYOR",
    save_failed_body: "Otomatik kayıt şu anda kullanılamıyor. Çıkmak için yeniden Oyundan çık seçeneğini seçin ve Kaydetmeden çık öğesini seçin.",
    mod_update_title: "NativeQuit güncellemesi",
    feature_alert_title: "NativeQuit'te Yeni",
    feature_save_line1: "Kaydet ve çık artık varsayılan olarak açık",
    feature_save_line2: "İstediğiniz zaman VISE Plugins -> Native Quit içinden kapatabilirsiniz.",
    feature_save_ini_line2: "Klasik çıkış için NativeQuit.ini içinde save_before_quit = false yapın",
    feature_random_bg_line1: "Rastgele çıkış arka planları artık aktif.",
    feature_random_bg_line2: "İstediğiniz zaman VISE Plugins -> Native Quit içinden kapatabilirsiniz.",
    feature_random_bg_ini_line2: "Sabit arka plan (1-20) için NativeQuit.ini içinde alert_background_random = false yapın.",
    feature_bg_pool_line1: "İsimli arka planlar, döngü seçimi ve canlı önizleme artık aktif.",
    feature_bg_pool_line2: "VISE Plugins -> Native Quit -> Arka Planlar sekmesinden özelleştirin.",
    feature_bg_pool_ini_line2: "Döngüye dahil edilecek arka planları NativeQuit.ini içindeki alert_background_pool ile seçin.",
    vise_required_title: "VISE güncellemesi gerekli",
    vise_recommended_title: "VISE güncellemesi önerilir",
    mod_line1: "v{latest} mevcut (kurulu: v{current})",
    mod_line2: "En son sürümü GitHub'dan indirin",
    mod_hint: "v{latest} çıktı (sizde v{current}). github.com/0xAuro/NativeQuit/releases adresinden indirin",
    vise_min_line1: "Kurulu VISE v{installed}, minimum v{target} sürümünden eski",
    vise_min_line2: "Hataları önlemek için VISE'i güncelleyin (warn_outdated_vise = false gizler)",
    vise_min_hint: "Kurulu VISE v{installed}, minimum v{target} sürümünden eski. Hataları önlemek için VISE'i güncelleyin. Gizlemek için NativeQuit.ini içinde warn_outdated_vise = false yapın.",
    vise_rec_line1: "Kurulu VISE v{installed} (önerilen: v{target})",
    vise_rec_line2: "Yeni özellikler ve düzeltmeler için VISE'i güncelleyin (warn_outdated_vise = false gizler)",
    vise_rec_hint: "Kurulu VISE v{installed}, önerilen v{target} sürümünden eski. Yeni özellikler ve düzeltmeler için VISE'i güncelleyin. Gizlemek için NativeQuit.ini içinde warn_outdated_vise = false yapın.",
    toast_timer: "({seconds} sn içinde gizlenir)",
    requested_by: "Talep eden",
};

pub(crate) fn table(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &EN,
        Lang::Fr => &FR,
        Lang::De => &DE,
        Lang::It => &IT,
        Lang::Es => &ES,
        Lang::Pt => &PT,
        Lang::Pl => &PL,
        Lang::Ru => &RU,
        Lang::Ko => &KO,
        Lang::Ja => &JA,
        Lang::Zh => &ZH,
        Lang::ZhTw => &ZH_TW,
        Lang::Tr => &TR,
    }
}

static DETECTED: AtomicU8 = AtomicU8::new(UNKNOWN);
static HOST_FALLBACK: AtomicU8 = AtomicU8::new(UNKNOWN);
static PINNED: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Remembers the language reported by the game (cheap, lock-free, idempotent).
pub fn set_detected(lang: Lang) {
    DETECTED.store(lang.index(), Ordering::Release);
}

/// Remembers the language configured in VISE's own menu settings as a fallback
/// when the game has not reported its language yet.
pub fn set_host_fallback(lang: Option<Lang>) {
    HOST_FALLBACK.store(lang.map_or(UNKNOWN, Lang::index), Ordering::Release);
}

/// Language read from VISE's menu settings, if available.
pub fn host_fallback() -> Option<Lang> {
    Lang::from_index(HOST_FALLBACK.load(Ordering::Acquire))
}

/// `language =` from `NativeQuit.ini`; `None` clears the pin and follows the game.
pub fn set_pinned(lang: Option<Lang>) {
    PINNED.store(lang.map_or(UNKNOWN, Lang::index), Ordering::Release);
}

/// Language pinned in the config, if any.
pub fn pinned() -> Option<Lang> {
    Lang::from_index(PINNED.load(Ordering::Acquire))
}

/// Language last reported by the game, if detection succeeded.
pub fn detected() -> Option<Lang> {
    Lang::from_index(DETECTED.load(Ordering::Acquire))
}

/// Picks the language to use: a pinned config value wins, then the language the
/// game reports, then the VISE menu fallback, then English. Kept free of process
/// state so it is testable.
pub fn resolve(pinned: Option<Lang>, detected: Option<Lang>, host_fallback: Option<Lang>) -> Lang {
    pinned.or(detected).or(host_fallback).unwrap_or(Lang::En)
}

/// Language the UI should use right now.
pub fn current() -> Lang {
    resolve(pinned(), detected(), host_fallback())
}

/// Static strings for the current language.
pub fn strings() -> &'static Strings {
    table(current())
}

/// Substitutes `{latest}`, `{current}`, `{installed}` and `{target}` placeholders.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (key, value) in values {
        text = text.replace(key, value);
    }
    text
}

/// Shortens text to a byte budget, cutting on a `char` boundary. VISE documents
/// its hint native as taking at most 255 bytes, and some languages run longer.
pub fn clamp_bytes(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LANGS: [Lang; 13] = [
        Lang::En,
        Lang::Fr,
        Lang::De,
        Lang::It,
        Lang::Es,
        Lang::Pt,
        Lang::Pl,
        Lang::Ru,
        Lang::Ko,
        Lang::Ja,
        Lang::Zh,
        Lang::ZhTw,
        Lang::Tr,
    ];

    const PLACEHOLDERS: [&str; 5] = [
        "{latest}",
        "{current}",
        "{installed}",
        "{target}",
        "{seconds}",
    ];

    fn placeholders_of(text: &str) -> Vec<&'static str> {
        PLACEHOLDERS
            .iter()
            .copied()
            .filter(|key| text.contains(key))
            .collect()
    }

    impl Strings {
        fn all_fields(&self) -> [(&'static str, &'static str); 39] {
            let Self {
                pause_label,
                modal_title,
                confirm_unsaved_title,
                modal_body,
                yes,
                no,
                save_body,
                save_alert_body,
                save_and_quit,
                quit_without_saving,
                cancel,
                exiting_title,
                saving,
                save_failed_title,
                save_failed_body,
                mod_update_title,
                feature_alert_title,
                feature_save_line1,
                feature_save_line2,
                feature_save_ini_line2,
                feature_random_bg_line1,
                feature_random_bg_line2,
                feature_random_bg_ini_line2,
                feature_bg_pool_line1,
                feature_bg_pool_line2,
                feature_bg_pool_ini_line2,
                vise_required_title,
                vise_recommended_title,
                mod_line1,
                mod_line2,
                mod_hint,
                vise_min_line1,
                vise_min_line2,
                vise_min_hint,
                vise_rec_line1,
                vise_rec_line2,
                vise_rec_hint,
                toast_timer,
                requested_by,
            } = *self;
            [
                ("pause_label", pause_label),
                ("modal_title", modal_title),
                ("confirm_unsaved_title", confirm_unsaved_title),
                ("modal_body", modal_body),
                ("yes", yes),
                ("no", no),
                ("save_body", save_body),
                ("save_alert_body", save_alert_body),
                ("save_and_quit", save_and_quit),
                ("quit_without_saving", quit_without_saving),
                ("cancel", cancel),
                ("exiting_title", exiting_title),
                ("saving", saving),
                ("save_failed_title", save_failed_title),
                ("save_failed_body", save_failed_body),
                ("mod_update_title", mod_update_title),
                ("feature_alert_title", feature_alert_title),
                ("feature_save_line1", feature_save_line1),
                ("feature_save_line2", feature_save_line2),
                ("feature_save_ini_line2", feature_save_ini_line2),
                ("feature_random_bg_line1", feature_random_bg_line1),
                ("feature_random_bg_line2", feature_random_bg_line2),
                ("feature_random_bg_ini_line2", feature_random_bg_ini_line2),
                ("feature_bg_pool_line1", feature_bg_pool_line1),
                ("feature_bg_pool_line2", feature_bg_pool_line2),
                ("feature_bg_pool_ini_line2", feature_bg_pool_ini_line2),
                ("vise_required_title", vise_required_title),
                ("vise_recommended_title", vise_recommended_title),
                ("mod_line1", mod_line1),
                ("mod_line2", mod_line2),
                ("mod_hint", mod_hint),
                ("vise_min_line1", vise_min_line1),
                ("vise_min_line2", vise_min_line2),
                ("vise_min_hint", vise_min_hint),
                ("vise_rec_line1", vise_rec_line1),
                ("vise_rec_line2", vise_rec_line2),
                ("vise_rec_hint", vise_rec_hint),
                ("toast_timer", toast_timer),
                ("requested_by", requested_by),
            ]
        }
    }

    #[test]
    fn every_table_matches_the_english_placeholder_set() {
        let english_fields = table(Lang::En).all_fields();
        for lang in ALL_LANGS {
            for ((name, value), (en_name, en_value)) in
                table(lang).all_fields().into_iter().zip(english_fields)
            {
                assert_eq!(name, en_name);
                assert!(!value.is_empty(), "{lang:?}.{name} must not be empty");
                assert!(
                    !value.contains('\0') && !value.chars().any(char::is_control),
                    "{lang:?}.{name} contains control or NUL char"
                );
                assert_eq!(
                    placeholders_of(value),
                    placeholders_of(en_value),
                    "{lang:?}.{name} placeholder drift"
                );
            }
        }
    }

    #[test]
    fn pause_labels_are_bounded_and_clean() {
        for lang in ALL_LANGS {
            let label = table(lang).pause_label;
            assert!(
                !label.is_empty() && label.len() <= 255,
                "{lang:?} pause_label length {} out of 1..=255",
                label.len()
            );
            assert!(
                !label.chars().any(char::is_control),
                "{lang:?} pause_label contains control char"
            );
        }
    }

    #[test]
    fn every_hint_fits_the_vise_255_byte_budget() {
        // Worst case: substituted versions longer than the placeholder itself.
        let values: [(&str, &str); 4] = [
            ("{latest}", "0.10.0-beta"),
            ("{current}", "0.10.0-alpha"),
            ("{installed}", "0.10.0-beta"),
            ("{target}", "0.10.0-beta"),
        ];
        // Keep in sync with `crate::feature_alert::FEATURES` so new feature alerts are covered.
        assert_eq!(crate::feature_alert::FEATURES.len(), 3);
        for lang in ALL_LANGS {
            let texts = table(lang);
            for field in [
                texts.mod_hint,
                texts.vise_min_hint,
                texts.vise_rec_hint,
                texts.save_failed_title,
                texts.save_failed_body,
            ] {
                let filled = fill(field, &values);
                assert!(
                    filled.len() <= 255,
                    "{lang:?} hint is {} bytes, over the 255 byte VISE budget",
                    filled.len()
                );
                assert_eq!(clamp_bytes(&filled, 255), filled, "{lang:?} hint clamped");
            }
            for (line1, line2) in [
                (texts.feature_save_line1, texts.feature_save_line2),
                (texts.feature_save_line1, texts.feature_save_ini_line2),
                (texts.feature_random_bg_line1, texts.feature_random_bg_line2),
                (
                    texts.feature_random_bg_line1,
                    texts.feature_random_bg_ini_line2,
                ),
                (texts.feature_bg_pool_line1, texts.feature_bg_pool_line2),
                (texts.feature_bg_pool_line1, texts.feature_bg_pool_ini_line2),
            ] {
                let joined = lang.join_sentences(line1, line2);
                assert!(
                    joined.len() <= 255,
                    "{lang:?} feature hint is {} bytes, over the 255 byte VISE budget: {joined}",
                    joined.len()
                );
                assert!(
                    !joined.contains("..")
                        && !joined.contains("。。")
                        && !joined.contains("。.")
                        && !joined.contains(".。"),
                    "{lang:?} feature hint has duplicate punctuation: {joined}"
                );
                assert_eq!(
                    clamp_bytes(&joined, 255),
                    joined,
                    "{lang:?} feature hint clamped"
                );
            }
        }
    }

    #[test]
    fn native_ids_map_onto_languages() {
        // The value a Russian client really reports, captured from
        // NativeQuit.log: joaat("ru") == 0xCF079985.
        assert_eq!(joaat("ru"), 0xCF07_9985);
        assert_eq!(from_native_id(0xCF07_9985), Some(Lang::Ru));
        assert_eq!(from_native_id(7), Some(Lang::Ru));
        assert_eq!(from_native_id(0), Some(Lang::En));
        assert_eq!(from_native_id(joaat("es")), Some(Lang::Es));
        assert_eq!(from_native_id(joaat("zh-cn")), Some(Lang::Zh));
        assert_eq!(from_native_id(joaat("zh-tw")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(joaat("zh-hant")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(joaat("chinesetrad")), Some(Lang::ZhTw));
        assert_eq!(from_native_id(9), Some(Lang::ZhTw));
        assert_eq!(from_native_id(12), Some(Lang::Zh));
        assert_eq!(from_native_id(joaat("pt-br")), Some(Lang::Pt));
        assert_eq!(from_native_id(joaat("turkish")), Some(Lang::Tr));
        assert_eq!(from_native_id(0xFFFF_FFFF), None);
    }

    #[test]
    fn config_codes_are_accepted_and_auto_clears_the_pin() {
        assert_eq!(Lang::parse("ru"), Some(Lang::Ru));
        assert_eq!(Lang::parse(" ru-RU "), Some(Lang::Ru));
        assert_eq!(Lang::parse("russian"), Some(Lang::Ru));
        assert_eq!(Lang::parse("zh-tw"), Some(Lang::ZhTw));
        assert_eq!(Lang::parse("cht"), Some(Lang::ZhTw));
        assert_eq!(Lang::parse("zh-cn"), Some(Lang::Zh));
        assert_eq!(Lang::parse("auto"), None);
        assert_eq!(Lang::parse(""), None);
        assert_eq!(Lang::parse("klingon"), None);
    }

    #[test]
    fn pinned_language_wins_over_detection_and_host_fallback() {
        assert_eq!(resolve(None, Some(Lang::De), Some(Lang::Zh)), Lang::De);
        assert_eq!(
            resolve(Some(Lang::Ru), Some(Lang::De), Some(Lang::Zh)),
            Lang::Ru
        );
        assert_eq!(resolve(Some(Lang::Ru), None, Some(Lang::Zh)), Lang::Ru);
        assert_eq!(resolve(None, None, Some(Lang::Zh)), Lang::Zh);
        assert_eq!(resolve(None, None, Some(Lang::ZhTw)), Lang::ZhTw);
        assert_eq!(resolve(None, None, None), Lang::En);
        assert_eq!(table(resolve(Some(Lang::Ru), None, None)).yes, RU.yes);
    }

    #[test]
    fn join_sentences_formats_locale_punctuation_without_double_periods() {
        assert_eq!(
            Lang::En.join_sentences("First sentence.", "Second sentence."),
            "First sentence. Second sentence."
        );
        assert_eq!(
            Lang::En.join_sentences("First sentence", "Second sentence"),
            "First sentence. Second sentence."
        );
        assert_eq!(
            Lang::Zh.join_sentences("第一句。", "第二句。"),
            "第一句。第二句。"
        );
        assert_eq!(
            Lang::Zh.join_sentences("第一句", "第二句"),
            "第一句。第二句。"
        );
        assert_eq!(
            Lang::ZhTw.join_sentences("第一句。", "第二句"),
            "第一句。第二句。"
        );
        assert_eq!(
            Lang::Ja.join_sentences("最初の文。", "次の文。"),
            "最初の文。次の文。"
        );
        assert_eq!(
            Lang::Ko.join_sentences("첫 문장.", "둘째 문장."),
            "첫 문장. 둘째 문장."
        );
        assert_eq!(Lang::En.join_sentences("", ""), "");
        assert_eq!(Lang::Zh.join_sentences("只有一句。", ""), "只有一句。");
        assert_eq!(Lang::En.join_sentences("", "Only second."), "Only second.");
    }

    #[test]
    fn format_requesters_uses_locale_separators() {
        assert_eq!(
            Lang::En.format_requesters(&["NativeFirstPerson", "NativeQuit"]),
            "Requested by: NativeFirstPerson, NativeQuit"
        );
        assert_eq!(
            Lang::Zh.format_requesters(&["NativeFirstPerson", "NativeQuit"]),
            "请求插件：NativeFirstPerson、NativeQuit"
        );
        assert_eq!(
            Lang::ZhTw.format_requesters(&["NativeFirstPerson", "NativeQuit"]),
            "請求者：NativeFirstPerson、NativeQuit"
        );
        assert_eq!(
            Lang::Ja.format_requesters(&["NativeFirstPerson", "NativeQuit"]),
            "要求元：NativeFirstPerson、NativeQuit"
        );
        assert_eq!(
            Lang::Zh.format_requesters(&["NativeQuit"]),
            "请求插件：NativeQuit"
        );
    }

    #[test]
    fn fill_substitutes_placeholders() {
        let text = fill(
            table(Lang::En).mod_line1,
            &[("{latest}", "0.3.0"), ("{current}", "0.2.1")],
        );
        assert_eq!(text, "v0.3.0 available (installed: v0.2.1)");
    }
}
