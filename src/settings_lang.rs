//! Localized static C-string tables for the native VISE Settings page across all 13
//! supported languages.
//!
//! Every field uses compile-time `c"..."` literals so building or rebuilding the native
//! Settings page performs zero heap allocations and cannot fail on interior NUL checks.

use std::ffi::{c_char, CStr};

use crate::lang::Lang;

/// Brand title for the native VISE Settings page, kept invariant across locales so
/// `VISE Plugins -> Native Quit` instructions remain accurate in every language.
pub(crate) const PAGE_TITLE: &CStr = c"Native Quit";

/// One language's complete set of native VISE Settings UI strings.
pub(crate) struct SettingsStrings {
    pub tab_quit: &'static CStr,
    pub tab_backgrounds: &'static CStr,
    pub tab_options: &'static CStr,
    pub section_quit_behavior: &'static CStr,
    pub save_before_quit_label: &'static CStr,
    pub save_before_quit_help: &'static CStr,
    pub skip_confirmation_label: &'static CStr,
    pub skip_confirmation_help: &'static CStr,
    pub native_alert_label: &'static CStr,
    pub native_alert_help: &'static CStr,
    pub section_alert_background: &'static CStr,
    pub alert_bg_random_label: &'static CStr,
    pub alert_bg_random_help: &'static CStr,
    pub alert_bg_label: &'static CStr,
    pub alert_bg_help: &'static CStr,
    pub section_classic_backgrounds: &'static CStr,
    pub section_extra_backgrounds: &'static CStr,
    pub bg_pool_toggle_help: &'static CStr,
    pub preview_in_pool: &'static CStr,
    pub preview_excluded: &'static CStr,
    pub preview_loading: &'static CStr,
    pub section_language: &'static CStr,
    pub language_label: &'static CStr,
    pub language_help: &'static CStr,
    pub section_updates: &'static CStr,
    pub check_updates_label: &'static CStr,
    pub check_updates_help: &'static CStr,
    pub warn_outdated_vise_label: &'static CStr,
    pub warn_outdated_vise_help: &'static CStr,
    pub background_options: [&'static CStr; 20],
    pub language_options: [&'static CStr; 14],
}

/// Builds the 14-item language picker list (`Auto` + 13 native language autonyms) matching
/// [`crate::native_settings::lang_to_list_index`] order.
const fn language_options_with_auto(auto_label: &'static CStr) -> [&'static CStr; 14] {
    [
        auto_label,
        c"English",
        c"Français",
        c"Deutsch",
        c"Italiano",
        c"Español",
        c"Português",
        c"Polski",
        c"Русский",
        c"한국어",
        c"日本語",
        c"简体中文",
        c"繁體中文",
        c"Türkçe",
    ]
}

const fn cstr_ptrs<const N: usize>(items: [&'static CStr; N]) -> [*const c_char; N] {
    let mut out = [std::ptr::null(); N];
    let mut i = 0;
    while i < N {
        out[i] = items[i].as_ptr();
        i += 1;
    }
    out
}

const EN: SettingsStrings = SettingsStrings {
    tab_quit: c"Quit & Alert",
    tab_backgrounds: c"Backgrounds",
    tab_options: c"Options",
    section_quit_behavior: c"Quit Behavior",
    save_before_quit_label: c"Save Before Quit",
    save_before_quit_help: c"Offer Save and Quit alongside Quit Without Saving in the confirmation screen. Off uses the classic YES / NO prompt.",
    skip_confirmation_label: c"Skip Confirmation",
    skip_confirmation_help: c"Exit immediately when selecting Quit Game in the Pause Menu without showing the confirmation screen.",
    native_alert_label: c"Native Full-Screen Alert",
    native_alert_help: c"Use the game's full-screen alert backdrop instead of the compact overlay panel whenever supported.",
    section_alert_background: c"Alert Background",
    alert_bg_random_label: c"Randomize Alert Background",
    alert_bg_random_help: c"Rotate randomly through the backgrounds enabled on the Backgrounds tab, never repeating recent picks.",
    alert_bg_label: c"Alert Background",
    alert_bg_help: c"Static backdrop behind the full-screen quit alert. Changing this turns off Randomize Alert Background.",
    section_classic_backgrounds: c"Classic Backdrops (1-6)",
    section_extra_backgrounds: c"Extra Silhouettes (7-20)",
    bg_pool_toggle_help: c"Include this backdrop in the random exit background rotation. At least one must stay enabled.",
    preview_in_pool: c"IN RANDOM POOL",
    preview_excluded: c"EXCLUDED FROM RANDOM",
    preview_loading: c"Loading preview...",
    section_language: c"Language",
    language_label: c"Language",
    language_help: c"Language for the Pause Menu entry, quit confirmation screen, and alerts. Auto follows the game's own language.",
    section_updates: c"Updates",
    check_updates_label: c"Check for Updates",
    check_updates_help: c"Check GitHub Releases once on startup and show a brief in-game toast when a newer NativeQuit version is out.",
    warn_outdated_vise_label: c"Warn Outdated VISE",
    warn_outdated_vise_help: c"Show a startup warning if the installed VISE version is below this release's minimum or recommended version.",
    background_options: [
        c"Barbed-Wire Fence (Pink)",
        c"Palm Trees (Pink)",
        c"Heels & Cash (Pink)",
        c"Pool & Flamingo Float (Blue)",
        c"Heels & Martini (Blue)",
        c"Flamingos (Blue)",
        c"Luxury Yacht",
        c"Supercar",
        c"City Skyline",
        c"Beach Umbrellas",
        c"Overhead Beach",
        c"Seaplane",
        c"Art Deco Hotel",
        c"Martini & Sunglasses",
        c"Pistol & Bullets",
        c"Marsh Grass",
        c"Palm Trees (Purple)",
        c"Palm Grove (Purple)",
        c"Palm Fronds",
        c"Pool Ladder (Blue)",
    ],
    language_options: language_options_with_auto(c"Auto (Follow Game)"),
};

const FR: SettingsStrings = SettingsStrings {
    tab_quit: c"Quitter et alerte",
    tab_backgrounds: c"Arrière-plans",
    tab_options: c"Options",
    section_quit_behavior: c"Comportement de sortie",
    save_before_quit_label: c"Sauvegarder avant de quitter",
    save_before_quit_help: c"Proposer Sauvegarder et quitter ainsi que Quitter sans sauvegarder sur l'écran de confirmation. Désactivé utilise l'invite classique OUI / NON.",
    skip_confirmation_label: c"Ignorer la confirmation",
    skip_confirmation_help: c"Quitter immédiatement en sélectionnant Quitter le jeu dans le menu Pause sans afficher l'écran de confirmation.",
    native_alert_label: c"Alerte plein écran native",
    native_alert_help: c"Utiliser l'arrière-plan d'alerte plein écran du jeu au lieu du panneau compact lorsque c'est pris en charge.",
    section_alert_background: c"Arrière-plan de l'alerte",
    alert_bg_random_label: c"Arrière-plan aléatoire",
    alert_bg_random_help: c"Alterner aléatoirement parmi les arrière-plans activés dans l'onglet Arrière-plans, sans répéter les plus récents.",
    alert_bg_label: c"Arrière-plan de l'alerte",
    alert_bg_help: c"Image fixe derrière l'alerte de sortie plein écran. Modifier cette option désactive Arrière-plan aléatoire.",
    section_classic_backgrounds: c"Fonds classiques (1-6)",
    section_extra_backgrounds: c"Silhouettes bonus (7-20)",
    bg_pool_toggle_help: c"Inclure cet arrière-plan dans la rotation aléatoire de sortie. Au moins un doit rester activé.",
    preview_in_pool: c"DANS LA ROTATION",
    preview_excluded: c"EXCLU DE LA ROTATION",
    preview_loading: c"Chargement de l'aperçu...",
    section_language: c"Langue",
    language_label: c"Langue",
    language_help: c"Langue de l'entrée du menu Pause, de l'écran de confirmation et des alertes. Auto suit la langue du jeu.",
    section_updates: c"Mises à jour",
    check_updates_label: c"Rechercher les mises à jour",
    check_updates_help: c"Vérifier GitHub Releases une fois au démarrage et afficher une brève notification en jeu lorsqu'une nouvelle version de NativeQuit est disponible.",
    warn_outdated_vise_label: c"Avertir si VISE est obsolète",
    warn_outdated_vise_help: c"Afficher un avertissement au démarrage si la version installée de VISE est inférieure à la version minimale ou recommandée.",
    background_options: [
        c"Clôture barbelée (Rose)",
        c"Palmiers (Rose)",
        c"Talons et billets (Rose)",
        c"Piscine et bouée flamant (Bleu)",
        c"Talons et martini (Bleu)",
        c"Flamants roses (Bleu)",
        c"Yacht de luxe",
        c"Voiture de sport",
        c"Horizon urbain",
        c"Parasols de plage",
        c"Plage vue du ciel",
        c"Hydravion",
        c"Hôtel Art déco",
        c"Martini et lunettes",
        c"Pistolet et balles",
        c"Herbes des marais",
        c"Palmiers (Violet)",
        c"Palmeraie (Violet)",
        c"Feuilles de palmier",
        c"Échelle de piscine (Bleu)",
    ],
    language_options: language_options_with_auto(c"Auto (suivre le jeu)"),
};

const DE: SettingsStrings = SettingsStrings {
    tab_quit: c"Beenden & Hinweis",
    tab_backgrounds: c"Hintergründe",
    tab_options: c"Optionen",
    section_quit_behavior: c"Beenden-Verhalten",
    save_before_quit_label: c"Vor dem Beenden speichern",
    save_before_quit_help: c"Zeigt Speichern und Beenden neben Ohne Speichern beenden im Bestätigungsbildschirm an. Aus nutzt die klassische JA / NEIN-Abfrage.",
    skip_confirmation_label: c"Bestätigung überspringen",
    skip_confirmation_help: c"Beendet das Spiel sofort bei Auswahl von Spiel beenden im Pausenmenü, ohne den Bestätigungsbildschirm anzuzeigen.",
    native_alert_label: c"Nativer Vollbild-Hinweis",
    native_alert_help: c"Nutzt den Vollbild-Hinweishintergrund des Spiels statt des kompakten Overlays, sofern unterstützt.",
    section_alert_background: c"Hinweishintergrund",
    alert_bg_random_label: c"Zufälliger Hinweishintergrund",
    alert_bg_random_help: c"Wechselt zufällig zwischen den im Tab Hintergründe aktivierten Bildern, ohne die letzten zu wiederholen.",
    alert_bg_label: c"Hinweishintergrund",
    alert_bg_help: c"Festes Bild hinter dem Vollbild-Beenden-Hinweis. Eine Änderung deaktiviert Zufälliger Hinweishintergrund.",
    section_classic_backgrounds: c"Klassische Hintergründe (1-6)",
    section_extra_backgrounds: c"Zusätzliche Silhouetten (7-20)",
    bg_pool_toggle_help: c"Diesen Hintergrund in die zufällige Rotation beim Beenden aufnehmen. Mindestens einer muss aktiv bleiben.",
    preview_in_pool: c"IN ZUFALLSROTATION",
    preview_excluded: c"AUSGESCHLOSSEN",
    preview_loading: c"Vorschau wird geladen...",
    section_language: c"Sprache",
    language_label: c"Sprache",
    language_help: c"Sprache für den Pausenmenü-Eintrag, den Bestätigungsbildschirm und Hinweise. Auto folgt der Spielsprache.",
    section_updates: c"Aktualisierungen",
    check_updates_label: c"Nach Updates suchen",
    check_updates_help: c"Prüft beim Start einmal GitHub Releases und zeigt eine kurze Meldung im Spiel an, wenn eine neuere NativeQuit-Version verfügbar ist.",
    warn_outdated_vise_label: c"Bei veraltetem VISE warnen",
    warn_outdated_vise_help: c"Zeigt beim Start eine Warnung an, wenn die installierte VISE-Version unter der Mindest- oder empfohlenen Version liegt.",
    background_options: [
        c"Stacheldrahtzaun (Pink)",
        c"Palmen (Pink)",
        c"High Heels & Geld (Pink)",
        c"Pool & Flamingo-Ring (Blau)",
        c"High Heels & Martini (Blau)",
        c"Flamingos (Blau)",
        c"Luxusjacht",
        c"Supersportwagen",
        c"Stadt-Skyline",
        c"Sonnenschirme am Strand",
        c"Strand von oben",
        c"Wasserflugzeug",
        c"Art-déco-Hotel",
        c"Martini & Sonnenbrille",
        c"Pistole & Patronen",
        c"Schilfgras",
        c"Palmen (Lila)",
        c"Palmenhain (Lila)",
        c"Palmwedel",
        c"Poolleiter (Blau)",
    ],
    language_options: language_options_with_auto(c"Auto (Spielsprache)"),
};

const IT: SettingsStrings = SettingsStrings {
    tab_quit: c"Uscita e avviso",
    tab_backgrounds: c"Sfondi",
    tab_options: c"Opzioni",
    section_quit_behavior: c"Comportamento di uscita",
    save_before_quit_label: c"Salva prima di uscire",
    save_before_quit_help: c"Mostra Salva ed esci insieme a Esci senza salvare nella schermata di conferma. Disattivato usa la richiesta classica SÌ / NO.",
    skip_confirmation_label: c"Salta conferma",
    skip_confirmation_help: c"Esci immediatamente selezionando Esci dal gioco nel menu di pausa senza mostrare la schermata di conferma.",
    native_alert_label: c"Avviso nativo a schermo intero",
    native_alert_help: c"Usa lo sfondo di avviso a schermo intero del gioco invece del pannello compatto quando supportato.",
    section_alert_background: c"Sfondo dell'avviso",
    alert_bg_random_label: c"Sfondo avviso casuale",
    alert_bg_random_help: c"Ruota casualmente tra gli sfondi attivi nella scheda Sfondi, senza ripetere gli ultimi.",
    alert_bg_label: c"Sfondo dell'avviso",
    alert_bg_help: c"Immagine fissa dietro l'avviso di uscita a schermo intero. Modificarla disattiva Sfondo avviso casuale.",
    section_classic_backgrounds: c"Sfondi classici (1-6)",
    section_extra_backgrounds: c"Sagome extra (7-20)",
    bg_pool_toggle_help: c"Includi questo sfondo nella rotazione casuale di uscita. Almeno uno deve restare attivo.",
    preview_in_pool: c"NELLA ROTAZIONE",
    preview_excluded: c"ESCLUSO",
    preview_loading: c"Caricamento anteprima...",
    section_language: c"Lingua",
    language_label: c"Lingua",
    language_help: c"Lingua per la voce del menu di pausa, la schermata di conferma e gli avvisi. Auto segue la lingua del gioco.",
    section_updates: c"Aggiornamenti",
    check_updates_label: c"Controlla aggiornamenti",
    check_updates_help: c"Controlla GitHub Releases una volta all'avvio e mostra un breve avviso in gioco quando è disponibile una versione più recente di NativeQuit.",
    warn_outdated_vise_label: c"Avvisa se VISE è obsoleto",
    warn_outdated_vise_help: c"Mostra un avviso all'avvio se la versione di VISE installata è inferiore a quella minima o consigliata.",
    background_options: [
        c"Recinzione spinata (Rosa)",
        c"Palme (Rosa)",
        c"Tacchi e banconote (Rosa)",
        c"Piscina e fenicottero (Blu)",
        c"Tacchi e martini (Blu)",
        c"Fenicotteri (Blu)",
        c"Yacht di lusso",
        c"Superauto",
        c"Profilo urbano",
        c"Ombrelloni da spiaggia",
        c"Spiaggia dall'alto",
        c"Idrovolante",
        c"Hotel Art Déco",
        c"Martini e occhiali",
        c"Pistola e proiettili",
        c"Erba di palude",
        c"Palme (Viola)",
        c"Palmeto (Viola)",
        c"Fronde di palma",
        c"Scaletta piscina (Blu)",
    ],
    language_options: language_options_with_auto(c"Auto (segui gioco)"),
};

const ES: SettingsStrings = SettingsStrings {
    tab_quit: c"Salida y aviso",
    tab_backgrounds: c"Fondos",
    tab_options: c"Opciones",
    section_quit_behavior: c"Comportamiento al salir",
    save_before_quit_label: c"Guardar antes de salir",
    save_before_quit_help: c"Muestra Guardar y salir junto con Salir sin guardar en la pantalla de confirmación. Desactivado usa el aviso clásico SÍ / NO.",
    skip_confirmation_label: c"Omitir confirmación",
    skip_confirmation_help: c"Salir inmediatamente al elegir Salir del juego en el menú de pausa sin mostrar la pantalla de confirmación.",
    native_alert_label: c"Aviso nativo a pantalla completa",
    native_alert_help: c"Usa el fondo de aviso a pantalla completa del juego en lugar del panel compacto cuando sea compatible.",
    section_alert_background: c"Fondo del aviso",
    alert_bg_random_label: c"Fondo del aviso aleatorio",
    alert_bg_random_help: c"Rota aleatoriamente entre los fondos activados en la pestaña Fondos, sin repetir los recientes.",
    alert_bg_label: c"Fondo del aviso",
    alert_bg_help: c"Imagen fija detrás del aviso de salida a pantalla completa. Cambiarla desactiva Fondo del aviso aleatorio.",
    section_classic_backgrounds: c"Fondos clásicos (1-6)",
    section_extra_backgrounds: c"Siluetas extra (7-20)",
    bg_pool_toggle_help: c"Incluir este fondo en la rotación aleatoria al salir. Debe quedar al menos uno activado.",
    preview_in_pool: c"EN ROTACIÓN",
    preview_excluded: c"EXCLUIDO",
    preview_loading: c"Cargando vista previa...",
    section_language: c"Idioma",
    language_label: c"Idioma",
    language_help: c"Idioma para la entrada del menú de pausa, la pantalla de confirmación y los avisos. Auto sigue el idioma del juego.",
    section_updates: c"Actualizaciones",
    check_updates_label: c"Buscar actualizaciones",
    check_updates_help: c"Comprueba GitHub Releases una vez al iniciar y muestra un breve aviso en el juego si hay una versión más reciente de NativeQuit.",
    warn_outdated_vise_label: c"Avisar si VISE está desactualizado",
    warn_outdated_vise_help: c"Muestra un aviso al iniciar si la versión instalada de VISE es anterior a la mínima o recomendada.",
    background_options: [
        c"Valla de púas (Rosa)",
        c"Palmeras (Rosa)",
        c"Tacones y billetes (Rosa)",
        c"Piscina y flamenco (Azul)",
        c"Tacones y martini (Azul)",
        c"Flamencos (Azul)",
        c"Yate de lujo",
        c"Superdeportivo",
        c"Horizonte urbano",
        c"Sombrillas de playa",
        c"Playa desde arriba",
        c"Hidroavión",
        c"Hotel Art Déco",
        c"Martini y gafas",
        c"Pistola y balas",
        c"Juncos de marisma",
        c"Palmeras (Morado)",
        c"Palmar (Morado)",
        c"Hojas de palmera",
        c"Escalera de piscina (Azul)",
    ],
    language_options: language_options_with_auto(c"Auto (seguir juego)"),
};

const PT: SettingsStrings = SettingsStrings {
    tab_quit: c"Saída e alerta",
    tab_backgrounds: c"Fundos",
    tab_options: c"Opções",
    section_quit_behavior: c"Comportamento ao sair",
    save_before_quit_label: c"Salvar antes de sair",
    save_before_quit_help: c"Oferece Salvar e sair junto com Sair sem salvar na tela de confirmação. Desativado usa a confirmação clássica SIM / NÃO.",
    skip_confirmation_label: c"Pular confirmação",
    skip_confirmation_help: c"Sai imediatamente ao selecionar Sair do jogo no menu de pausa sem exibir a tela de confirmação.",
    native_alert_label: c"Alerta nativo em tela cheia",
    native_alert_help: c"Usa o fundo de alerta em tela cheia do jogo em vez do painel compacto sempre que houver suporte.",
    section_alert_background: c"Fundo do alerta",
    alert_bg_random_label: c"Fundo do alerta aleatório",
    alert_bg_random_help: c"Alterna aleatoriamente entre os fundos ativados na aba Fundos, sem repetir os recentes.",
    alert_bg_label: c"Fundo do alerta",
    alert_bg_help: c"Imagem fixa atrás do alerta de saída em tela cheia. Alterar esta opção desativa Fundo do alerta aleatório.",
    section_classic_backgrounds: c"Fundos clássicos (1-6)",
    section_extra_backgrounds: c"Silhuetas extras (7-20)",
    bg_pool_toggle_help: c"Incluir este fundo na rotação aleatória de saída. Pelo menos um deve permanecer ativado.",
    preview_in_pool: c"NA ROTAÇÃO",
    preview_excluded: c"EXCLUÍDO",
    preview_loading: c"Carregando prévia...",
    section_language: c"Idioma",
    language_label: c"Idioma",
    language_help: c"Idioma do item no menu de pausa, da tela de confirmação de saída e dos alertas. Auto segue o idioma do jogo.",
    section_updates: c"Atualizações",
    check_updates_label: c"Verificar atualizações",
    check_updates_help: c"Verifica o GitHub Releases uma vez ao iniciar e mostra um breve aviso no jogo quando houver uma versão mais recente do NativeQuit.",
    warn_outdated_vise_label: c"Avisar sobre VISE desatualizado",
    warn_outdated_vise_help: c"Exibe um aviso ao iniciar se a versão instalada do VISE for anterior à mínima ou recomendada para este lançamento.",
    background_options: [
        c"Cerca de arame (Rosa)",
        c"Palmeiras (Rosa)",
        c"Saltos e dinheiro (Rosa)",
        c"Piscina e boia flamingo (Azul)",
        c"Saltos e martini (Azul)",
        c"Flamingos (Azul)",
        c"Iate de luxo",
        c"Supercarro",
        c"Horizonte da cidade",
        c"Guarda-sóis na praia",
        c"Praia vista de cima",
        c"Hidroavião",
        c"Hotel Art Déco",
        c"Martini e óculos",
        c"Pistola e balas",
        c"Capim do pântano",
        c"Palmeiras (Roxo)",
        c"Palmeiral (Roxo)",
        c"Folhas de palmeira",
        c"Escada de piscina (Azul)",
    ],
    language_options: language_options_with_auto(c"Auto (seguir jogo)"),
};

const PL: SettingsStrings = SettingsStrings {
    tab_quit: c"Wyjście i alert",
    tab_backgrounds: c"Tła",
    tab_options: c"Opcje",
    section_quit_behavior: c"Zachowanie wyjścia",
    save_before_quit_label: c"Zapisz przed wyjściem",
    save_before_quit_help: c"Pokazuje Zapisz i wyjdź obok Wyjdź bez zapisywania na ekranie potwierdzenia. Wyłączenie przywraca klasyczne pytanie TAK / NIE.",
    skip_confirmation_label: c"Pomiń potwierdzenie",
    skip_confirmation_help: c"Zamyka grę od razu po wybraniu Wyjdź z gry w menu pauzy, bez pokazywania ekranu potwierdzenia.",
    native_alert_label: c"Natywny alert pełnoekranowy",
    native_alert_help: c"Używa pełnoekranowego tła alertu gry zamiast kompaktowego panelu nakładki, gdy jest to obsługiwane.",
    section_alert_background: c"Tło alertu",
    alert_bg_random_label: c"Losowe tło alertu",
    alert_bg_random_help: c"Losuje spośród teł włączonych w zakładce Tła, bez powtarzania ostatnich wyborów.",
    alert_bg_label: c"Tło alertu",
    alert_bg_help: c"Stały obraz za pełnoekranowym alertem wyjścia. Zmiana tej opcji wyłącza Losowe tło alertu.",
    section_classic_backgrounds: c"Klasyczne tła (1-6)",
    section_extra_backgrounds: c"Dodatkowe sylwetki (7-20)",
    bg_pool_toggle_help: c"Uwzględnij to tło w losowej rotacji ekranu wyjścia. Przynajmniej jedno musi zostać włączone.",
    preview_in_pool: c"W ROTACJI",
    preview_excluded: c"WYKLUCZONE",
    preview_loading: c"Wczytywanie podglądu...",
    section_language: c"Język",
    language_label: c"Język",
    language_help: c"Język pozycji w menu pauzy, ekranu potwierdzenia wyjścia i alertów. Auto dopasowuje się do języka gry.",
    section_updates: c"Aktualizacje",
    check_updates_label: c"Sprawdzaj aktualizacje",
    check_updates_help: c"Sprawdza GitHub Releases raz przy uruchomieniu i pokazuje krótkie powiadomienie w grze, gdy dostępna jest nowsza wersja NativeQuit.",
    warn_outdated_vise_label: c"Ostrzegaj o starym VISE",
    warn_outdated_vise_help: c"Pokazuje ostrzeżenie przy uruchomieniu, jeśli zainstalowana wersja VISE jest starsza niż minimalna lub zalecana.",
    background_options: [
        c"Ogrodzenie z drutu (Różowy)",
        c"Palmy (Różowy)",
        c"Szpilki i gotówka (Różowy)",
        c"Basen i dmuchany flaming (Niebieski)",
        c"Szpilki i martini (Niebieski)",
        c"Flamingi (Niebieski)",
        c"Luksusowy jacht",
        c"Supersamochód",
        c"Panorama miasta",
        c"Parasole plażowe",
        c"Plaża z góry",
        c"Wodnosamolot",
        c"Hotel Art Déco",
        c"Martini i okulary",
        c"Pistolet i naboje",
        c"Trawy bagienne",
        c"Palmy (Fioletowy)",
        c"Gaj palmowy (Fioletowy)",
        c"Liście palmowe",
        c"Drabinka basenowa (Niebieski)",
    ],
    language_options: language_options_with_auto(c"Auto (język gry)"),
};

const RU: SettingsStrings = SettingsStrings {
    tab_quit: c"Выход и экран",
    tab_backgrounds: c"Фоны",
    tab_options: c"Параметры",
    section_quit_behavior: c"Поведение выхода",
    save_before_quit_label: c"Сохранять перед выходом",
    save_before_quit_help: c"Показывать «Сохранить и выйти» рядом с «Выйти без сохранения» на экране подтверждения. Если выкл., используется классический запрос ДА / НЕТ.",
    skip_confirmation_label: c"Пропускать подтверждение",
    skip_confirmation_help: c"Выходить сразу после выбора «Выйти из игры» в меню паузы без экрана подтверждения.",
    native_alert_label: c"Нативный полноэкранный экран",
    native_alert_help: c"Использовать полноэкранный фон уведомления игры вместо компактной панели, если это поддерживается.",
    section_alert_background: c"Фон экрана выхода",
    alert_bg_random_label: c"Случайный фон экрана выхода",
    alert_bg_random_help: c"Случайно чередовать фоны, включённые на вкладке «Фоны», без повторения недавних.",
    alert_bg_label: c"Фон экрана выхода",
    alert_bg_help: c"Фиксированное изображение за полноэкранным экраном выхода. Изменение отключает случайный фон.",
    section_classic_backgrounds: c"Классические фоны (1-6)",
    section_extra_backgrounds: c"Дополнительные силуэты (7-20)",
    bg_pool_toggle_help: c"Включить этот фон в случайную ротацию экрана выхода. Хотя бы один должен оставаться активным.",
    preview_in_pool: c"В РОТАЦИИ",
    preview_excluded: c"ИСКЛЮЧЁН",
    preview_loading: c"Загрузка предпросмотра...",
    section_language: c"Язык",
    language_label: c"Язык",
    language_help: c"Язык пункта меню паузы, экрана подтверждения выхода и уведомлений. «Авто» следует языку игры.",
    section_updates: c"Обновления",
    check_updates_label: c"Проверять обновления",
    check_updates_help: c"Проверять GitHub Releases один раз при запуске и показывать короткое уведомление в игре при выходе новой версии NativeQuit.",
    warn_outdated_vise_label: c"Предупреждать об устаревшем VISE",
    warn_outdated_vise_help: c"Показывать предупреждение при запуске, если установленная версия VISE ниже минимальной или рекомендуемой.",
    background_options: [
        c"Колючая проволока (розовый)",
        c"Пальмы (розовый)",
        c"Каблуки и купюры (розовый)",
        c"Бассейн и круг-фламинго (синий)",
        c"Каблуки и мартини (синий)",
        c"Фламинго (синий)",
        c"Роскошная яхта",
        c"Суперкар",
        c"Панорама города",
        c"Пляжные зонты",
        c"Пляж сверху",
        c"Гидросамолёт",
        c"Отель ар-деко",
        c"Мартини и очки",
        c"Пистолет и патроны",
        c"Болотные травы",
        c"Пальмы (фиолетовый)",
        c"Пальмовая роща (фиолетовый)",
        c"Пальмовые листья",
        c"Лестница бассейна (синий)",
    ],
    language_options: language_options_with_auto(c"Авто (язык игры)"),
};

const KO: SettingsStrings = SettingsStrings {
    tab_quit: c"종료 및 알림",
    tab_backgrounds: c"배경",
    tab_options: c"옵션",
    section_quit_behavior: c"종료 동작",
    save_before_quit_label: c"종료 전 저장",
    save_before_quit_help: c"확인 화면에서 저장하지 않고 종료와 함께 저장하고 종료를 표시합니다. 끄면 기본 예 / 아니요 확인 창을 사용합니다.",
    skip_confirmation_label: c"확인 건너뛰기",
    skip_confirmation_help: c"일시 정지 메뉴에서 게임 종료를 선택하면 확인 화면 없이 즉시 종료합니다.",
    native_alert_label: c"네이티브 전체 화면 알림",
    native_alert_help: c"지원되는 경우 작은 오버레이 패널 대신 게임의 전체 화면 알림 배경을 사용합니다.",
    section_alert_background: c"알림 배경",
    alert_bg_random_label: c"무작위 알림 배경",
    alert_bg_random_help: c"배경 탭에서 켠 배경들 중에서 최근 항목과 겹치지 않게 무작위로 순환합니다.",
    alert_bg_label: c"알림 배경",
    alert_bg_help: c"전체 화면 종료 알림 뒤의 고정 배경입니다. 변경하면 무작위 알림 배경이 꺼집니다.",
    section_classic_backgrounds: c"기본 배경 (1-6)",
    section_extra_backgrounds: c"추가 실루엣 (7-20)",
    bg_pool_toggle_help: c"이 배경을 종료 화면 무작위 순환 목록에 포함합니다. 최소 1개는 켜져 있어야 합니다.",
    preview_in_pool: c"무작위 포함",
    preview_excluded: c"제외됨",
    preview_loading: c"미리보기 불러오는 중...",
    section_language: c"언어",
    language_label: c"언어",
    language_help: c"일시 정지 메뉴 항목, 종료 확인 화면 및 알림의 언어입니다. 자동은 게임 언어를 따릅니다.",
    section_updates: c"업데이트",
    check_updates_label: c"업데이트 확인",
    check_updates_help: c"시작 시 GitHub Releases를 한 번 확인하고 새 NativeQuit 버전이 있으면 게임 내 짧은 알림을 표시합니다.",
    warn_outdated_vise_label: c"구버전 VISE 경고",
    warn_outdated_vise_help: c"설치된 VISE 버전이 이 릴리스의 최소 또는 권장 버전보다 낮으면 시작 시 경고를 표시합니다.",
    background_options: [
        c"철조망 울타리 (핑크)",
        c"야자수 (핑크)",
        c"하이힐과 지폐 (핑크)",
        c"수영장과 플라밍고 튜브 (블루)",
        c"하이힐과 마티니 (블루)",
        c"플라밍고 한 쌍 (블루)",
        c"럭셔리 요트",
        c"슈퍼카",
        c"도시 스카이라인",
        c"해변 파라솔",
        c"위에서 본 해변",
        c"수상 비행기",
        c"아르데코 호텔",
        c"마티니와 선글라스",
        c"권총과 탄환",
        c"습지 갈대",
        c"야자수 (퍼플)",
        c"야자수 숲 (퍼플)",
        c"야자수 잎",
        c"수영장 사다리 (블루)",
    ],
    language_options: language_options_with_auto(c"자동 (게임 언어 따르기)"),
};

const JA: SettingsStrings = SettingsStrings {
    tab_quit: c"終了と警告画面",
    tab_backgrounds: c"背景",
    tab_options: c"オプション",
    section_quit_behavior: c"終了の動作",
    save_before_quit_label: c"終了前にセーブ",
    save_before_quit_help: c"確認画面に「セーブせずに終了」と並べて「セーブして終了」を表示します。オフ時は従来の「はい / いいえ」確認になります。",
    skip_confirmation_label: c"確認画面をスキップ",
    skip_confirmation_help: c"ポーズメニューで「ゲームを終了」を選んだ際、確認画面を表示せず即座に終了します。",
    native_alert_label: c"ネイティブ全画面アラート",
    native_alert_help: c"対応している場合、簡易オーバーレイではなくゲームの全画面警告背景を使用します。",
    section_alert_background: c"警告画面の背景",
    alert_bg_random_label: c"背景をランダム表示",
    alert_bg_random_help: c"「背景」タブで有効にした画像から、直前の重複を避けてランダムに表示します。",
    alert_bg_label: c"警告画面の背景",
    alert_bg_help: c"全画面の終了確認に表示する固定背景です。変更すると「背景をランダム表示」がオフになります。",
    section_classic_backgrounds: c"クラシック背景 (1-6)",
    section_extra_backgrounds: c"追加シルエット (7-20)",
    bg_pool_toggle_help: c"この背景をランダム表示の候補に含めます。最低1つはオンのままにする必要があります。",
    preview_in_pool: c"ランダム候補",
    preview_excluded: c"除外中",
    preview_loading: c"プレビュー読込中...",
    section_language: c"言語",
    language_label: c"言語",
    language_help: c"ポーズメニュー項目、終了確認画面、および通知の言語です。自動はゲームの言語設定に従います。",
    section_updates: c"アップデート",
    check_updates_label: c"アップデートを確認",
    check_updates_help: c"起動時に一度 GitHub Releases を確認し、新しい NativeQuit がある場合にゲーム内で通知します。",
    warn_outdated_vise_label: c"古い VISE を警告",
    warn_outdated_vise_help: c"インストール済みの VISE が最低要件または推奨バージョン未満の場合、起動時に警告を表示します。",
    background_options: [
        c"有刺鉄線フェンス（ピンク）",
        c"ヤシの木（ピンク）",
        c"ヒールと札束（ピンク）",
        c"プールとフラミンゴ浮き輪（ブルー）",
        c"ヒールとマティーニ（ブルー）",
        c"フラミンゴ（ブルー）",
        c"ラグジュアリーヨット",
        c"スーパーカー",
        c"都市のスカイライン",
        c"ビーチパラソル",
        c"真上から見たビーチ",
        c"水上飛行機",
        c"アールデコ・ホテル",
        c"マティーニとサングラス",
        c"ハンドガンと弾丸",
        c"湿地のススキ",
        c"ヤシの木（パープル）",
        c"ヤシ並木（パープル）",
        c"ヤシの葉",
        c"プールのはしご（ブルー）",
    ],
    language_options: language_options_with_auto(c"自動（ゲームに合わせる）"),
};

const ZH: SettingsStrings = SettingsStrings {
    tab_quit: c"退出与提示",
    tab_backgrounds: c"背景",
    tab_options: c"选项",
    section_quit_behavior: c"退出行为",
    save_before_quit_label: c"退出前保存",
    save_before_quit_help:
        c"在确认界面中同时提供“保存并退出”与“不保存直接退出”。关闭后将使用经典的“是 / 否”确认提示。",
    skip_confirmation_label: c"跳过退出确认",
    skip_confirmation_help: c"在暂停菜单中选择“退出游戏”时立即退出，不再显示确认界面。",
    native_alert_label: c"原生全屏提示",
    native_alert_help: c"在支持的情况下使用游戏原生全屏提示背景，替代紧凑浮层面板。",
    section_alert_background: c"提示界面背景",
    alert_bg_random_label: c"随机提示背景",
    alert_bg_random_help: c"在“背景”标签页启用的图片中随机轮换，不会连续重复最近展示过的背景。",
    alert_bg_label: c"提示界面背景",
    alert_bg_help: c"全屏退出提示的固定背景图片。更改此项会自动关闭“随机提示背景”。",
    section_classic_backgrounds: c"经典背景（1-6）",
    section_extra_backgrounds: c"扩展剪影（7-20）",
    bg_pool_toggle_help: c"将此背景加入随机退出背景轮换池。至少保留一项开启。",
    preview_in_pool: c"已加入随机池",
    preview_excluded: c"已排除",
    preview_loading: c"正在加载预览...",
    section_language: c"语言",
    language_label: c"语言",
    language_help: c"设置暂停菜单项、退出确认界面与提示通知的语言。“自动”将跟随游戏当前语言。",
    section_updates: c"更新",
    check_updates_label: c"检查更新",
    check_updates_help:
        c"启动时检查一次 GitHub Releases，若有新版 NativeQuit 则在游戏中显示简短通知。",
    warn_outdated_vise_label: c"VISE 过旧警告",
    warn_outdated_vise_help:
        c"当已安装的 VISE 版本低于本版本最低要求或建议版本时，在启动时显示警告提示。",
    background_options: [
        c"铁丝网围栏（粉色）",
        c"棕榈树（粉色）",
        c"高跟鞋与钞票（粉色）",
        c"泳池与火烈鸟浮圈（蓝色）",
        c"高跟鞋与马提尼（蓝色）",
        c"双火烈鸟（蓝色）",
        c"豪华游艇",
        c"超级跑车",
        c"城市天际线",
        c"沙滩遮阳伞",
        c"俯瞰沙滩",
        c"水上飞机",
        c"装饰艺术酒店",
        c"马提尼与墨镜",
        c"手枪与子弹",
        c"湿地芦苇",
        c"棕榈树（紫色）",
        c"棕榈树林（紫色）",
        c"棕榈叶",
        c"泳池扶梯（蓝色）",
    ],
    language_options: language_options_with_auto(c"自动（跟随游戏）"),
};

const ZH_TW: SettingsStrings = SettingsStrings {
    tab_quit: c"結束與提示",
    tab_backgrounds: c"背景",
    tab_options: c"選項",
    section_quit_behavior: c"結束行為",
    save_before_quit_label: c"結束前儲存",
    save_before_quit_help: c"在確認畫面中同時提供「儲存並結束」與「不儲存直接結束」。關閉後將使用經典的「是 / 否」確認提示。",
    skip_confirmation_label: c"略過結束確認",
    skip_confirmation_help: c"在暫停選單中選擇「結束遊戲」時立即結束，不再顯示確認畫面。",
    native_alert_label: c"原生全螢幕提示",
    native_alert_help: c"在支援的情況下使用遊戲原生全螢幕提示背景，替代精簡浮層面板。",
    section_alert_background: c"提示畫面背景",
    alert_bg_random_label: c"隨機提示背景",
    alert_bg_random_help: c"在「背景」分頁啟用的圖片中隨機輪換，不會連續重複最近顯示過的背景。",
    alert_bg_label: c"提示畫面背景",
    alert_bg_help: c"全螢幕結束提示的固定背景圖片。變更此項會自動關閉「隨機提示背景」。",
    section_classic_backgrounds: c"經典背景（1-6）",
    section_extra_backgrounds: c"擴充剪影（7-20）",
    bg_pool_toggle_help: c"將此背景加入隨機結束背景輪換池。至少保留一項開啟。",
    preview_in_pool: c"已加入隨機池",
    preview_excluded: c"已排除",
    preview_loading: c"正在載入預覽...",
    section_language: c"語言",
    language_label: c"語言",
    language_help: c"設定暫停選單項目、結束確認畫面與提示通知的語言。「自動」將跟隨遊戲目前語言。",
    section_updates: c"更新",
    check_updates_label: c"檢查更新",
    check_updates_help: c"啟動時檢查一次 GitHub Releases，若有新版 NativeQuit 則在遊戲中顯示簡短通知。",
    warn_outdated_vise_label: c"VISE 過舊警告",
    warn_outdated_vise_help: c"當已安裝的 VISE 版本低於本版本最低需求或建議版本時，在啟動時顯示警告提示。",
    background_options: [
        c"鐵絲網圍欄（粉色）",
        c"棕櫚樹（粉色）",
        c"高跟鞋與鈔票（粉色）",
        c"泳池與紅鶴浮圈（藍色）",
        c"高跟鞋與馬丁尼（藍色）",
        c"雙紅鶴（藍色）",
        c"豪華遊艇",
        c"超級跑車",
        c"城市天際線",
        c"沙灘陽傘",
        c"俯瞰沙灘",
        c"水上飛機",
        c"裝飾藝術飯店",
        c"馬丁尼與墨鏡",
        c"手槍與子彈",
        c"濕地蘆葦",
        c"棕櫚樹（紫色）",
        c"棕櫚樹林（紫色）",
        c"棕櫚葉",
        c"泳池扶梯（藍色）",
    ],
    language_options: language_options_with_auto(c"自動（跟隨遊戲）"),
};

const TR: SettingsStrings = SettingsStrings {
    tab_quit: c"Çıkış ve Uyarı",
    tab_backgrounds: c"Arka Planlar",
    tab_options: c"Seçenekler",
    section_quit_behavior: c"Çıkış Davranışı",
    save_before_quit_label: c"Çıkmadan Önce Kaydet",
    save_before_quit_help: c"Onay ekranında Kaydetmeden çık ile birlikte Kaydet ve çık seçeneğini sunar. Kapalıyken klasik EVET / HAYIR sorusunu kullanır.",
    skip_confirmation_label: c"Onayı Atla",
    skip_confirmation_help: c"Duraklatma Menüsünde Oyundan çık seçildiğinde onay ekranı göstermeden hemen çıkar.",
    native_alert_label: c"Yerel Tam Ekran Uyarı",
    native_alert_help: c"Desteklendiğinde kompakt yer paylaşımı paneli yerine oyunun tam ekran uyarı arka planını kullanır.",
    section_alert_background: c"Uyarı Arka Planı",
    alert_bg_random_label: c"Rastgele Uyarı Arka Planı",
    alert_bg_random_help: c"Arka Planlar sekmesinde açık olan arka planlar arasında son seçimleri tekrarlamadan rastgele döner.",
    alert_bg_label: c"Uyarı Arka Planı",
    alert_bg_help: c"Tam ekran çıkış uyarısının arkasındaki sabit arka plan. Bunu değiştirmek Rastgele Uyarı Arka Planı seçeneğini kapatır.",
    section_classic_backgrounds: c"Klasik Arka Planlar (1-6)",
    section_extra_backgrounds: c"Ek Silüetler (7-20)",
    bg_pool_toggle_help: c"Bu arka planı rastgele çıkış döngüsüne dahil et. En az bir arka plan açık kalmalıdır.",
    preview_in_pool: c"RASTGELE DÖNGÜDE",
    preview_excluded: c"HARİÇ TUTULDU",
    preview_loading: c"Önizleme yükleniyor...",
    section_language: c"Dil",
    language_label: c"Dil",
    language_help: c"Duraklatma Menüsü öğesi, çıkış onay ekranı ve uyarıların dili. Otomatik, oyunun kendi dilini izler.",
    section_updates: c"Güncellemeler",
    check_updates_label: c"Güncellemeleri Denetle",
    check_updates_help: c"Başlangıçta GitHub Releases'i bir kez denetler ve daha yeni bir NativeQuit sürümü varsa oyun içi kısa bir bildirim gösterir.",
    warn_outdated_vise_label: c"Eski VISE Uyarısı",
    warn_outdated_vise_help: c"Kurulu VISE sürümü bu sürümün minimum veya önerilen sürümünden eskiyse başlangıçta uyarı gösterir.",
    background_options: [
        c"Dikenli Tel Çit (Pembe)",
        c"Palmiyeler (Pembe)",
        c"Topuklu ve Banknotlar (Pembe)",
        c"Havuz ve Flamingo Simit (Mavi)",
        c"Topuklu ve Martini (Mavi)",
        c"Flamingolar (Mavi)",
        c"Lüks Yat",
        c"Süper Otomobil",
        c"Şehir Silüeti",
        c"Plaj Şemsiyeleri",
        c"Kuş Bakışı Plaj",
        c"Deniz Uçağı",
        c"Art Deco Otel",
        c"Martini ve Güneş Gözlüğü",
        c"Tabanca ve Mermiler",
        c"Bataklık Sazlığı",
        c"Palmiyeler (Mor)",
        c"Palmiye Korusu (Mor)",
        c"Palmiye Yaprakları",
        c"Havuz Merdiveni (Mavi)",
    ],
    language_options: language_options_with_auto(c"Otomatik (Oyunu İzle)"),
};

/// Returns the localized native Settings string table for `lang`.
pub(crate) const fn table(lang: Lang) -> &'static SettingsStrings {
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

/// Returns a `'static` C-pointer array matching `table(lang).background_options`.
pub(crate) const fn background_option_ptrs(lang: Lang) -> &'static [*const c_char; 20] {
    match lang {
        Lang::En => &const { cstr_ptrs(EN.background_options) },
        Lang::Fr => &const { cstr_ptrs(FR.background_options) },
        Lang::De => &const { cstr_ptrs(DE.background_options) },
        Lang::It => &const { cstr_ptrs(IT.background_options) },
        Lang::Es => &const { cstr_ptrs(ES.background_options) },
        Lang::Pt => &const { cstr_ptrs(PT.background_options) },
        Lang::Pl => &const { cstr_ptrs(PL.background_options) },
        Lang::Ru => &const { cstr_ptrs(RU.background_options) },
        Lang::Ko => &const { cstr_ptrs(KO.background_options) },
        Lang::Ja => &const { cstr_ptrs(JA.background_options) },
        Lang::Zh => &const { cstr_ptrs(ZH.background_options) },
        Lang::ZhTw => &const { cstr_ptrs(ZH_TW.background_options) },
        Lang::Tr => &const { cstr_ptrs(TR.background_options) },
    }
}

/// Returns a `'static` C-pointer array matching `table(lang).language_options`.
pub(crate) const fn language_option_ptrs(lang: Lang) -> &'static [*const c_char; 14] {
    match lang {
        Lang::En => &const { cstr_ptrs(EN.language_options) },
        Lang::Fr => &const { cstr_ptrs(FR.language_options) },
        Lang::De => &const { cstr_ptrs(DE.language_options) },
        Lang::It => &const { cstr_ptrs(IT.language_options) },
        Lang::Es => &const { cstr_ptrs(ES.language_options) },
        Lang::Pt => &const { cstr_ptrs(PT.language_options) },
        Lang::Pl => &const { cstr_ptrs(PL.language_options) },
        Lang::Ru => &const { cstr_ptrs(RU.language_options) },
        Lang::Ko => &const { cstr_ptrs(KO.language_options) },
        Lang::Ja => &const { cstr_ptrs(JA.language_options) },
        Lang::Zh => &const { cstr_ptrs(ZH.language_options) },
        Lang::ZhTw => &const { cstr_ptrs(ZH_TW.language_options) },
        Lang::Tr => &const { cstr_ptrs(TR.language_options) },
    }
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

    impl SettingsStrings {
        fn scalar_fields(&self) -> [(&'static str, &'static CStr); 29] {
            [
                ("tab_quit", self.tab_quit),
                ("tab_backgrounds", self.tab_backgrounds),
                ("tab_options", self.tab_options),
                ("section_quit_behavior", self.section_quit_behavior),
                ("save_before_quit_label", self.save_before_quit_label),
                ("save_before_quit_help", self.save_before_quit_help),
                ("skip_confirmation_label", self.skip_confirmation_label),
                ("skip_confirmation_help", self.skip_confirmation_help),
                ("native_alert_label", self.native_alert_label),
                ("native_alert_help", self.native_alert_help),
                ("section_alert_background", self.section_alert_background),
                ("alert_bg_random_label", self.alert_bg_random_label),
                ("alert_bg_random_help", self.alert_bg_random_help),
                ("alert_bg_label", self.alert_bg_label),
                ("alert_bg_help", self.alert_bg_help),
                (
                    "section_classic_backgrounds",
                    self.section_classic_backgrounds,
                ),
                ("section_extra_backgrounds", self.section_extra_backgrounds),
                ("bg_pool_toggle_help", self.bg_pool_toggle_help),
                ("preview_in_pool", self.preview_in_pool),
                ("preview_excluded", self.preview_excluded),
                ("preview_loading", self.preview_loading),
                ("section_language", self.section_language),
                ("language_label", self.language_label),
                ("language_help", self.language_help),
                ("section_updates", self.section_updates),
                ("check_updates_label", self.check_updates_label),
                ("check_updates_help", self.check_updates_help),
                ("warn_outdated_vise_label", self.warn_outdated_vise_label),
                ("warn_outdated_vise_help", self.warn_outdated_vise_help),
            ]
        }
    }

    fn assert_valid_cstr(lang: Lang, name: &str, value: &CStr) {
        let text = value
            .to_str()
            .unwrap_or_else(|e| panic!("{lang:?}.{name} is not valid UTF-8: {e}"));
        assert!(!text.trim().is_empty(), "{lang:?}.{name} is empty");
        assert!(
            !text.chars().any(char::is_control),
            "{lang:?}.{name} contains control characters: {text:?}"
        );
    }

    #[test]
    fn page_title_is_invariant_brand_name() {
        assert_eq!(PAGE_TITLE.to_str().unwrap(), "Native Quit");
    }

    #[test]
    fn every_language_has_valid_non_empty_utf8_strings_and_expected_option_counts() {
        for lang in ALL_LANGS {
            let strings = table(lang);
            for (name, value) in strings.scalar_fields() {
                assert_valid_cstr(lang, name, value);
            }
            assert_eq!(strings.background_options.len(), 20);
            assert_eq!(background_option_ptrs(lang).len(), 20);
            for (idx, value) in strings.background_options.iter().enumerate() {
                assert_valid_cstr(lang, &format!("background_options[{idx}]"), value);
                assert_eq!(background_option_ptrs(lang)[idx], value.as_ptr());
            }
            assert_eq!(strings.language_options.len(), 14);
            assert_eq!(language_option_ptrs(lang).len(), 14);
            for (idx, value) in strings.language_options.iter().enumerate() {
                assert_valid_cstr(lang, &format!("language_options[{idx}]"), value);
                assert_eq!(language_option_ptrs(lang)[idx], value.as_ptr());
            }
        }
    }

    #[test]
    fn non_english_tables_localize_ui_fields_and_preserve_language_autonyms() {
        let en = table(Lang::En);
        let en_fields = en.scalar_fields();
        for lang in ALL_LANGS {
            if lang == Lang::En {
                continue;
            }
            let strings = table(lang);
            for ((name, value), (_, en_value)) in
                strings.scalar_fields().iter().zip(en_fields.iter())
            {
                if lang == Lang::Fr && *name == "tab_options" {
                    assert_eq!(*value, c"Options");
                    continue;
                }
                assert_ne!(
                    value, en_value,
                    "{lang:?}.{name} was not localized (matches English)"
                );
            }
            for (idx, (bg, en_bg)) in strings
                .background_options
                .iter()
                .zip(en.background_options.iter())
                .enumerate()
            {
                assert_ne!(
                    bg, en_bg,
                    "{lang:?}.background_options[{idx}] was not localized"
                );
            }
            assert_ne!(
                strings.language_options[0], en.language_options[0],
                "{lang:?}.language_options[0] (Auto) was not localized"
            );
            assert_eq!(
                &strings.language_options[1..],
                &en.language_options[1..],
                "{lang:?} language autonyms diverged from canonical order"
            );
        }
    }
}
