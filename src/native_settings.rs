//! Native Settings Page integration via VISE `vise_core_get_gameui_api`.
//!
//! When the active VISE runtime exposes Native Settings Pages, `NativeQuit` registers a
//! **Native Quit** entry inside VISE's Plugins menu so players can edit every `NativeQuit.ini`
//! option in-game (native tabs, section headers, switches, option pickers, descriptions, and
//! Restore Default / Restore All).

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::config::{self, LiveConfigSnapshot};
use crate::lang::{self, Lang};
use crate::settings_lang::{self, SettingsStrings};

const VISE_OK: i32 = 0;

const VISE_SETTINGS_ROW_BOOL: u32 = 0;
const VISE_SETTINGS_ROW_LIST: u32 = 3;

const GAMEUI_OFF_SIZE: usize = 0;
const GAMEUI_OFF_CTX: usize = 16;
const GAMEUI_OFF_PAGE_CREATE: usize = 792;
const GAMEUI_OFF_PAGE_DESTROY: usize = 800;
const GAMEUI_OFF_TAB_ADD: usize = 808;
const GAMEUI_OFF_SECTION_ADD: usize = 816;
const GAMEUI_OFF_ROW_ADD: usize = 824;
const GAMEUI_OFF_ROW_SET_INT: usize = 832;
const GAMEUI_OFF_ROW_POLL: usize = 856;
const GAMEUI_OFF_PAGE_OPEN: usize = 864;
const GAMEUI_OFF_PAGE_IS_OPEN: usize = 872;
const GAMEUI_MIN_SIZE_SETTINGS_PAGES: usize = GAMEUI_OFF_PAGE_IS_OPEN + size_of::<usize>();

const OPEN_GRACE: Duration = Duration::from_millis(1500);

#[repr(C)]
struct ViseGameUiSettingsRowDesc {
    size: u32,
    kind: u32,
    label: *const c_char,
    help: *const c_char,
    int_value: i32,
    int_min: i32,
    int_max: i32,
    int_step: i32,
    int_default: i32,
    float_value: f32,
    float_min: f32,
    float_max: f32,
    float_step: f32,
    float_default: f32,
    options: *const *const c_char,
    option_count: u32,
    flags: u32,
}

type GetGameUiApiFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type PageCreateFn = unsafe extern "C" fn(*mut c_void, *const c_char, *mut u32) -> i32;
type PageDestroyFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type TabAddFn = unsafe extern "C" fn(*mut c_void, u32, *const c_char, *mut u32) -> i32;
type SectionAddFn = unsafe extern "C" fn(*mut c_void, u32, *const c_char, *mut u32) -> i32;
type RowAddFn =
    unsafe extern "C" fn(*mut c_void, u32, *const ViseGameUiSettingsRowDesc, *mut u32) -> i32;
type RowSetIntFn = unsafe extern "C" fn(*mut c_void, u32, i32) -> i32;
type RowPollFn = unsafe extern "C" fn(*mut c_void, u32, *mut i32, *mut f32, *mut i32) -> i32;
type PageOpenFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type PageIsOpenFn = unsafe extern "C" fn(*mut c_void, u32, *mut i32) -> i32;

#[derive(Clone, Copy)]
struct SettingsPagesApi {
    ctx: *mut c_void,
    page_create: PageCreateFn,
    page_destroy: PageDestroyFn,
    tab_add: TabAddFn,
    section_add: SectionAddFn,
    row_add: RowAddFn,
    row_set_int: RowSetIntFn,
    row_poll: RowPollFn,
    page_open: PageOpenFn,
    page_is_open: PageIsOpenFn,
}

// SAFETY: VISE's `vise_gameui_api_v1` function pointers and `ctx` are process-lifetime runtime
// pointers designed for cross-thread access (UI, script, and render threads).
unsafe impl Send for SettingsPagesApi {}

impl SettingsPagesApi {
    fn from_raw_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() < GAMEUI_MIN_SIZE_SETTINGS_PAGES {
            return None;
        }
        let reported_size = read_u32(buf, GAMEUI_OFF_SIZE)? as usize;
        if reported_size < GAMEUI_MIN_SIZE_SETTINGS_PAGES || reported_size > buf.len() {
            return None;
        }
        let ctx = read_ptr::<c_void>(buf, GAMEUI_OFF_CTX)?;
        if ctx.is_null() {
            return None;
        }
        Some(Self {
            ctx,
            page_create: read_opt_fn::<PageCreateFn>(buf, GAMEUI_OFF_PAGE_CREATE)?,
            page_destroy: read_opt_fn::<PageDestroyFn>(buf, GAMEUI_OFF_PAGE_DESTROY)?,
            tab_add: read_opt_fn::<TabAddFn>(buf, GAMEUI_OFF_TAB_ADD)?,
            section_add: read_opt_fn::<SectionAddFn>(buf, GAMEUI_OFF_SECTION_ADD)?,
            row_add: read_opt_fn::<RowAddFn>(buf, GAMEUI_OFF_ROW_ADD)?,
            row_set_int: read_opt_fn::<RowSetIntFn>(buf, GAMEUI_OFF_ROW_SET_INT)?,
            row_poll: read_opt_fn::<RowPollFn>(buf, GAMEUI_OFF_ROW_POLL)?,
            page_open: read_opt_fn::<PageOpenFn>(buf, GAMEUI_OFF_PAGE_OPEN)?,
            page_is_open: read_opt_fn::<PageIsOpenFn>(buf, GAMEUI_OFF_PAGE_IS_OPEN)?,
        })
    }

    fn resolve() -> Option<Self> {
        const VISE_CORE_W: &[u16] = &[
            b'v' as u16,
            b'i' as u16,
            b's' as u16,
            b'e' as u16,
            b'_' as u16,
            b'c' as u16,
            b'o' as u16,
            b'r' as u16,
            b'e' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        // SAFETY: queries an already-loaded `vise_core.dll` module without loading new DLLs,
        // resolves `vise_core_get_gameui_api`, and copies at most `buf.len()` bytes into an
        // aligned stack buffer before validating `size`.
        unsafe {
            let h = GetModuleHandleW(VISE_CORE_W.as_ptr());
            if h.is_null() {
                return None;
            }
            let raw_fn = GetProcAddress(h, c"vise_core_get_gameui_api".as_ptr().cast())?;
            let get_api: GetGameUiApiFn = std::mem::transmute(raw_fn);
            let mut storage = [0u64; GAMEUI_MIN_SIZE_SETTINGS_PAGES.div_ceil(8)];
            let byte_len = storage.len() * size_of::<u64>();
            if get_api(storage.as_mut_ptr().cast::<c_void>(), byte_len as u32) == 0 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), byte_len);
            Self::from_raw_bytes(bytes)
        }
    }
}

fn read_u32(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off + 4)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_ptr<T>(buf: &[u8], off: usize) -> Option<*mut T> {
    let slice = buf.get(off..off + size_of::<usize>())?;
    let arr: [u8; size_of::<usize>()] = slice.try_into().ok()?;
    Some(usize::from_le_bytes(arr) as *mut T)
}

fn read_opt_fn<T: Copy>(buf: &[u8], off: usize) -> Option<T> {
    let slice = buf.get(off..off + size_of::<Option<T>>())?;
    // SAFETY: `slice` has exact length `size_of::<Option<T>>()` where `T` is a C function pointer
    // with null-pointer niche optimization, matching the C ABI pointer layout.
    unsafe { slice.as_ptr().cast::<Option<T>>().read_unaligned() }
}

/// Pure: maps an optional pinned language to its `LANGUAGE_OPTIONS` index (`0` = Auto).
pub(crate) const fn lang_to_list_index(lang: Option<Lang>) -> i32 {
    match lang {
        None => 0,
        Some(Lang::En) => 1,
        Some(Lang::Fr) => 2,
        Some(Lang::De) => 3,
        Some(Lang::It) => 4,
        Some(Lang::Es) => 5,
        Some(Lang::Pt) => 6,
        Some(Lang::Pl) => 7,
        Some(Lang::Ru) => 8,
        Some(Lang::Ko) => 9,
        Some(Lang::Ja) => 10,
        Some(Lang::Zh) => 11,
        Some(Lang::ZhTw) => 12,
        Some(Lang::Tr) => 13,
    }
}

/// Pure: maps a `LANGUAGE_OPTIONS` index back to an optional pinned language (`0` = Auto).
pub(crate) const fn list_index_to_lang(idx: i32) -> Option<Lang> {
    match idx {
        1 => Some(Lang::En),
        2 => Some(Lang::Fr),
        3 => Some(Lang::De),
        4 => Some(Lang::It),
        5 => Some(Lang::Es),
        6 => Some(Lang::Pt),
        7 => Some(Lang::Pl),
        8 => Some(Lang::Ru),
        9 => Some(Lang::Ko),
        10 => Some(Lang::Ja),
        11 => Some(Lang::Zh),
        12 => Some(Lang::ZhTw),
        13 => Some(Lang::Tr),
        _ => None,
    }
}

/// Pure: maps a stored alert background (`1..=20`) to its `BACKGROUND_OPTIONS` index (`0..=19`).
pub(crate) fn bg_to_list_index(bg: u8) -> i32 {
    i32::from(bg.clamp(1, crate::native_alert::MAX_BACKGROUND_COUNT) - 1)
}

/// Pure: maps a `BACKGROUND_OPTIONS` index (`0..=19`) to a stored alert background (`1..=20`).
pub(crate) fn list_index_to_bg(idx: i32) -> u8 {
    (idx.clamp(0, i32::from(crate::native_alert::MAX_BACKGROUND_COUNT - 1)) + 1) as u8
}

/// Pure: reconciles `(alert_background_random, alert_background)` after polling both rows.
///
/// Picking a specific static picture automatically turns `alert_background_random` off so the
/// chosen picture takes effect immediately. When both rows change in the same poll (e.g.
/// Restore All) with `alert_background_random` turning on, the toggle wins cleanly.
pub(crate) fn reconcile_background_pair(
    prev_random: bool,
    prev_bg: u8,
    random_val: i32,
    random_changed: bool,
    bg_idx: i32,
    bg_changed: bool,
) -> (bool, u8, Option<i32>) {
    let next_bg = if bg_changed {
        list_index_to_bg(bg_idx)
    } else {
        prev_bg
    };
    if random_changed && random_val != 0 {
        return (true, next_bg, None);
    }
    if bg_changed && prev_random && !random_changed {
        return (false, next_bg, Some(0));
    }
    let next_random = if random_changed {
        random_val != 0
    } else {
        prev_random
    };
    (next_random, next_bg, None)
}

#[derive(Clone, Copy)]
struct NativePageHandles {
    api: SettingsPagesApi,
    page_id: u32,
    save_before_quit_id: u32,
    skip_confirmation_id: u32,
    native_alert_id: u32,
    alert_bg_random_id: u32,
    alert_bg_id: u32,
    language_id: u32,
    check_updates_id: u32,
    warn_outdated_vise_id: u32,
}

impl NativePageHandles {
    fn all_row_ids(self) -> [u32; 8] {
        [
            self.save_before_quit_id,
            self.skip_confirmation_id,
            self.native_alert_id,
            self.alert_bg_random_id,
            self.alert_bg_id,
            self.language_id,
            self.check_updates_id,
            self.warn_outdated_vise_id,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageAction {
    Reuse,
    BuildFresh,
    Rebuild,
}

fn plan_page_action(has_handles: bool, built_lang: Option<Lang>, target_lang: Lang) -> PageAction {
    if !has_handles {
        return PageAction::BuildFresh;
    }
    if built_lang == Some(target_lang) {
        PageAction::Reuse
    } else {
        PageAction::Rebuild
    }
}

struct ControllerState {
    handles: Option<NativePageHandles>,
    built_lang: Option<Lang>,
    opened_at: Option<Instant>,
    seen_open: bool,
}

static CONTROLLER: Mutex<ControllerState> = Mutex::new(ControllerState {
    handles: None,
    built_lang: None,
    opened_at: None,
    seen_open: false,
});
static NATIVE_ACTIVE: AtomicBool = AtomicBool::new(false);

fn make_bool_desc(
    label: &'static CStr,
    help: &'static CStr,
    initial: i32,
    default: i32,
) -> ViseGameUiSettingsRowDesc {
    ViseGameUiSettingsRowDesc {
        size: size_of::<ViseGameUiSettingsRowDesc>() as u32,
        kind: VISE_SETTINGS_ROW_BOOL,
        label: label.as_ptr(),
        help: help.as_ptr(),
        int_value: initial,
        int_min: 0,
        int_max: 1,
        int_step: 1,
        int_default: default,
        float_value: 0.0,
        float_min: 0.0,
        float_max: 0.0,
        float_step: 0.0,
        float_default: 0.0,
        options: std::ptr::null(),
        option_count: 0,
        flags: 0,
    }
}

fn make_list_desc(
    label: &'static CStr,
    help: &'static CStr,
    options: &'static [*const c_char],
    initial: i32,
    default: i32,
) -> ViseGameUiSettingsRowDesc {
    ViseGameUiSettingsRowDesc {
        size: size_of::<ViseGameUiSettingsRowDesc>() as u32,
        kind: VISE_SETTINGS_ROW_LIST,
        label: label.as_ptr(),
        help: help.as_ptr(),
        int_value: initial,
        int_min: 0,
        int_max: options.len().saturating_sub(1) as i32,
        int_step: 1,
        int_default: default,
        float_value: 0.0,
        float_min: 0.0,
        float_max: 0.0,
        float_step: 0.0,
        float_default: 0.0,
        options: options.as_ptr(),
        option_count: options.len() as u32,
        flags: 0,
    }
}

unsafe fn add_row(
    api: &SettingsPagesApi,
    section_id: u32,
    desc: &ViseGameUiSettingsRowDesc,
) -> Option<u32> {
    let mut id = 0u32;
    // SAFETY: `api` is a validated `SettingsPagesApi` and `desc`/`id` are valid pointers.
    let status = unsafe { (api.row_add)(api.ctx, section_id, desc, &raw mut id) };
    (status == VISE_OK && id != 0).then_some(id)
}

fn build_quit_tab(
    api: &SettingsPagesApi,
    page_id: u32,
    snap: LiveConfigSnapshot,
    strings: &'static SettingsStrings,
    bg_options: &'static [*const c_char; 20],
) -> Option<(u32, u32, u32, u32, u32)> {
    let mut tab_quit = 0u32;
    let mut sec_behavior = 0u32;
    let mut sec_background = 0u32;
    // SAFETY: `api` and `page_id` are valid; all labels/help/option pointers are `'static`.
    unsafe {
        if (api.tab_add)(
            api.ctx,
            page_id,
            strings.tab_quit.as_ptr(),
            &raw mut tab_quit,
        ) != VISE_OK
            || tab_quit == 0
        {
            return None;
        }
        if (api.section_add)(
            api.ctx,
            tab_quit,
            strings.section_quit_behavior.as_ptr(),
            &raw mut sec_behavior,
        ) != VISE_OK
            || sec_behavior == 0
        {
            return None;
        }
        let save_before_quit_id = add_row(
            api,
            sec_behavior,
            &make_bool_desc(
                strings.save_before_quit_label,
                strings.save_before_quit_help,
                i32::from(snap.save_before_quit),
                1,
            ),
        )?;
        let skip_confirmation_id = add_row(
            api,
            sec_behavior,
            &make_bool_desc(
                strings.skip_confirmation_label,
                strings.skip_confirmation_help,
                i32::from(snap.skip_confirmation),
                0,
            ),
        )?;
        let native_alert_id = add_row(
            api,
            sec_behavior,
            &make_bool_desc(
                strings.native_alert_label,
                strings.native_alert_help,
                i32::from(snap.native_alert),
                1,
            ),
        )?;

        if (api.section_add)(
            api.ctx,
            tab_quit,
            strings.section_alert_background.as_ptr(),
            &raw mut sec_background,
        ) != VISE_OK
            || sec_background == 0
        {
            return None;
        }
        let alert_bg_random_id = add_row(
            api,
            sec_background,
            &make_bool_desc(
                strings.alert_bg_random_label,
                strings.alert_bg_random_help,
                i32::from(snap.alert_background_random),
                1,
            ),
        )?;
        let alert_bg_id = add_row(
            api,
            sec_background,
            &make_list_desc(
                strings.alert_bg_label,
                strings.alert_bg_help,
                bg_options,
                bg_to_list_index(snap.alert_background),
                1,
            ),
        )?;
        Some((
            save_before_quit_id,
            skip_confirmation_id,
            native_alert_id,
            alert_bg_random_id,
            alert_bg_id,
        ))
    }
}

fn build_options_tab(
    api: &SettingsPagesApi,
    page_id: u32,
    snap: LiveConfigSnapshot,
    strings: &'static SettingsStrings,
    lang_options: &'static [*const c_char; 14],
) -> Option<(u32, u32, u32)> {
    let mut tab_options = 0u32;
    let mut sec_general = 0u32;
    let mut sec_updates = 0u32;
    // SAFETY: `api` and `page_id` are valid; all labels/help/option pointers are `'static`.
    unsafe {
        if (api.tab_add)(
            api.ctx,
            page_id,
            strings.tab_options.as_ptr(),
            &raw mut tab_options,
        ) != VISE_OK
            || tab_options == 0
        {
            return None;
        }
        if (api.section_add)(
            api.ctx,
            tab_options,
            strings.section_language.as_ptr(),
            &raw mut sec_general,
        ) != VISE_OK
            || sec_general == 0
        {
            return None;
        }
        let language_id = add_row(
            api,
            sec_general,
            &make_list_desc(
                strings.language_label,
                strings.language_help,
                lang_options,
                lang_to_list_index(snap.language),
                0,
            ),
        )?;
        if (api.section_add)(
            api.ctx,
            tab_options,
            strings.section_updates.as_ptr(),
            &raw mut sec_updates,
        ) != VISE_OK
            || sec_updates == 0
        {
            return None;
        }
        let check_updates_id = add_row(
            api,
            sec_updates,
            &make_bool_desc(
                strings.check_updates_label,
                strings.check_updates_help,
                i32::from(snap.check_updates),
                1,
            ),
        )?;
        let warn_outdated_vise_id = add_row(
            api,
            sec_updates,
            &make_bool_desc(
                strings.warn_outdated_vise_label,
                strings.warn_outdated_vise_help,
                i32::from(snap.warn_outdated_vise),
                1,
            ),
        )?;
        Some((language_id, check_updates_id, warn_outdated_vise_id))
    }
}

fn build_page(
    api: SettingsPagesApi,
    snap: LiveConfigSnapshot,
    lang: Lang,
) -> Option<NativePageHandles> {
    let strings = settings_lang::table(lang);
    let bg_options = settings_lang::background_option_ptrs(lang);
    let lang_options = settings_lang::language_option_ptrs(lang);
    let mut page_id = 0u32;
    // SAFETY: `api` was validated from `vise_core_get_gameui_api` and labels are static CStrs.
    unsafe {
        if (api.page_create)(
            api.ctx,
            settings_lang::PAGE_TITLE.as_ptr(),
            &raw mut page_id,
        ) != VISE_OK
            || page_id == 0
        {
            return None;
        }
    }
    let built = build_quit_tab(&api, page_id, snap, strings, bg_options).and_then(
        |(
            save_before_quit_id,
            skip_confirmation_id,
            native_alert_id,
            alert_bg_random_id,
            alert_bg_id,
        )| {
            build_options_tab(&api, page_id, snap, strings, lang_options).map(
                |(language_id, check_updates_id, warn_outdated_vise_id)| NativePageHandles {
                    api,
                    page_id,
                    save_before_quit_id,
                    skip_confirmation_id,
                    native_alert_id,
                    alert_bg_random_id,
                    alert_bg_id,
                    language_id,
                    check_updates_id,
                    warn_outdated_vise_id,
                },
            )
        },
    );
    if built.is_none() {
        // SAFETY: cleans up partially constructed page on failure.
        unsafe {
            let _ = (api.page_destroy)(api.ctx, page_id);
        }
    }
    built
}

fn sync_handles_from_snapshot(h: &NativePageHandles, snap: LiveConfigSnapshot) {
    // SAFETY: `h.api` and all row IDs belong to the live native settings page owned by `CONTROLLER`.
    unsafe {
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.save_before_quit_id,
            i32::from(snap.save_before_quit),
        );
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.skip_confirmation_id,
            i32::from(snap.skip_confirmation),
        );
        let _ = (h.api.row_set_int)(h.api.ctx, h.native_alert_id, i32::from(snap.native_alert));
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.alert_bg_random_id,
            i32::from(snap.alert_background_random),
        );
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.alert_bg_id,
            bg_to_list_index(snap.alert_background),
        );
        let _ = (h.api.row_set_int)(h.api.ctx, h.language_id, lang_to_list_index(snap.language));
        let _ = (h.api.row_set_int)(h.api.ctx, h.check_updates_id, i32::from(snap.check_updates));
        let _ = (h.api.row_set_int)(
            h.api.ctx,
            h.warn_outdated_vise_id,
            i32::from(snap.warn_outdated_vise),
        );
    }
}

fn poll_row(api: &SettingsPagesApi, row_id: u32) -> Option<(i32, bool)> {
    let mut val = 0i32;
    let mut changed = 0i32;
    // SAFETY: `api` and `row_id` belong to our active native settings page; stack outputs are valid.
    let status = unsafe {
        (api.row_poll)(
            api.ctx,
            row_id,
            &raw mut val,
            std::ptr::null_mut(),
            &raw mut changed,
        )
    };
    (status == VISE_OK).then_some((val, changed != 0))
}

fn poll_rows_and_apply(h: &NativePageHandles) {
    let prev = config::snapshot();
    let mut next = prev;

    if let Some((v, true)) = poll_row(&h.api, h.save_before_quit_id) {
        next.save_before_quit = v != 0;
    }
    if let Some((v, true)) = poll_row(&h.api, h.skip_confirmation_id) {
        next.skip_confirmation = v != 0;
    }
    if let Some((v, true)) = poll_row(&h.api, h.native_alert_id) {
        next.native_alert = v != 0;
    }
    if let (Some((rand_v, rand_ch)), Some((bg_v, bg_ch))) = (
        poll_row(&h.api, h.alert_bg_random_id),
        poll_row(&h.api, h.alert_bg_id),
    ) {
        if rand_ch || bg_ch {
            let (next_rand, next_bg, sync_rand) = reconcile_background_pair(
                prev.alert_background_random,
                prev.alert_background,
                rand_v,
                rand_ch,
                bg_v,
                bg_ch,
            );
            next.alert_background_random = next_rand;
            next.alert_background = next_bg;
            if let Some(toggle_v) = sync_rand {
                // SAFETY: `h.api` and `h.alert_bg_random_id` belong to our live page.
                unsafe {
                    let _ = (h.api.row_set_int)(h.api.ctx, h.alert_bg_random_id, toggle_v);
                }
            }
        }
    }
    if let Some((v, true)) = poll_row(&h.api, h.language_id) {
        next.language = list_index_to_lang(v);
    }
    if let Some((v, true)) = poll_row(&h.api, h.check_updates_id) {
        next.check_updates = v != 0;
    }
    if let Some((v, true)) = poll_row(&h.api, h.warn_outdated_vise_id) {
        next.warn_outdated_vise = v != 0;
    }

    if next != prev {
        config::apply_live_in_memory(next);
    }
}

fn destroy_existing_page(guard: &mut ControllerState) -> Option<SettingsPagesApi> {
    guard.built_lang = None;
    guard.opened_at = None;
    guard.seen_open = false;
    NATIVE_ACTIVE.store(false, Ordering::Release);
    let old = guard.handles.take()?;
    // SAFETY: `old.api` and `old.page_id` belong to our live native settings page.
    unsafe {
        let _ = (old.api.page_destroy)(old.api.ctx, old.page_id);
    }
    Some(old.api)
}

fn ensure_page_for_lang(
    guard: &mut ControllerState,
    snap: LiveConfigSnapshot,
    target_lang: Lang,
    resolve_api: impl FnOnce() -> Option<SettingsPagesApi>,
) -> Option<NativePageHandles> {
    let api = match plan_page_action(guard.handles.is_some(), guard.built_lang, target_lang) {
        PageAction::Reuse => return guard.handles,
        PageAction::Rebuild => destroy_existing_page(guard).or_else(resolve_api)?,
        PageAction::BuildFresh => resolve_api()?,
    };
    let handles = build_page(api, snap, target_lang)?;
    guard.handles = Some(handles);
    guard.built_lang = Some(target_lang);
    Some(handles)
}

/// Returns `true` when the active VISE runtime exposes the Native Settings Pages API.
pub(crate) fn is_available() -> bool {
    SettingsPagesApi::resolve().is_some()
}

/// Opens the native VISE Settings Page for `NativeQuit`, syncing live config values first.
pub(crate) fn try_open_from_live_config() -> bool {
    config::reload_if_changed();
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let snap = config::snapshot();
    let Some(h) =
        ensure_page_for_lang(&mut guard, snap, lang::current(), SettingsPagesApi::resolve)
    else {
        return false;
    };
    sync_handles_from_snapshot(&h, snap);
    // Drain any stale change flags before opening so opening never rewrites INI needlessly.
    for row_id in h.all_row_ids() {
        let _ = poll_row(&h.api, row_id);
    }
    // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
    let status = unsafe { (h.api.page_open)(h.api.ctx, h.page_id) };
    if status != VISE_OK {
        return false;
    }
    guard.opened_at = Some(Instant::now());
    guard.seen_open = false;
    NATIVE_ACTIVE.store(true, Ordering::Release);
    true
}

/// Polls active native Settings rows on each DX12 HUD frame while our page is open.
pub(crate) fn poll_if_active() {
    if !NATIVE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(h) = guard.handles else {
        NATIVE_ACTIVE.store(false, Ordering::Release);
        return;
    };
    poll_rows_and_apply(&h);
    let mut is_open = 0i32;
    // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
    let open_ok =
        unsafe { (h.api.page_is_open)(h.api.ctx, h.page_id, &raw mut is_open) == VISE_OK };
    if open_ok && is_open != 0 {
        guard.seen_open = true;
        return;
    }
    let past_grace = guard.opened_at.is_none_or(|t| t.elapsed() >= OPEN_GRACE);
    if guard.seen_open || past_grace {
        guard.opened_at = None;
        guard.seen_open = false;
        NATIVE_ACTIVE.store(false, Ordering::Release);
    }
}

/// Called from `on_tick` once gameplay resumes to clear active state cleanly.
pub(crate) fn on_tick_resumed() {
    if !NATIVE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let still_open = guard.handles.is_some_and(|h| {
        let mut is_open = 0i32;
        // SAFETY: `h.api` and `h.page_id` belong to our live native settings page.
        unsafe {
            (h.api.page_is_open)(h.api.ctx, h.page_id, &raw mut is_open) == VISE_OK && is_open != 0
        }
    });
    if !still_open {
        guard.opened_at = None;
        guard.seen_open = false;
        NATIVE_ACTIVE.store(false, Ordering::Release);
    }
}

/// Destroys the registered native Settings page on plugin shutdown / hot-reload.
pub(crate) fn shutdown() {
    let mut guard = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = destroy_existing_page(&mut guard);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_row_desc_matches_c_abi_layout() {
        assert_eq!(size_of::<ViseGameUiSettingsRowDesc>(), 80);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, size), 0);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, kind), 4);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, label), 8);
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, help), 16);
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, int_value),
            24
        );
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, float_value),
            44
        );
        assert_eq!(std::mem::offset_of!(ViseGameUiSettingsRowDesc, options), 64);
        assert_eq!(
            std::mem::offset_of!(ViseGameUiSettingsRowDesc, option_count),
            72
        );
    }

    #[test]
    fn language_list_round_trips_auto_and_every_language() {
        let all = [
            None,
            Some(Lang::En),
            Some(Lang::Fr),
            Some(Lang::De),
            Some(Lang::It),
            Some(Lang::Es),
            Some(Lang::Pt),
            Some(Lang::Pl),
            Some(Lang::Ru),
            Some(Lang::Ko),
            Some(Lang::Ja),
            Some(Lang::Zh),
            Some(Lang::ZhTw),
            Some(Lang::Tr),
        ];
        assert_eq!(
            all.len(),
            settings_lang::table(Lang::En).language_options.len()
        );
        for (expected_idx, lang) in all.iter().enumerate() {
            let idx = lang_to_list_index(*lang);
            assert_eq!(idx, expected_idx as i32);
            assert_eq!(list_index_to_lang(idx), *lang);
        }
        assert_eq!(list_index_to_lang(-1), None);
        assert_eq!(list_index_to_lang(99), None);
    }

    #[test]
    fn page_action_plans_build_reuse_and_rebuild_on_language_change() {
        assert_eq!(
            plan_page_action(false, None, Lang::En),
            PageAction::BuildFresh
        );
        assert_eq!(
            plan_page_action(false, Some(Lang::En), Lang::En),
            PageAction::BuildFresh
        );
        assert_eq!(
            plan_page_action(true, Some(Lang::En), Lang::En),
            PageAction::Reuse
        );
        assert_eq!(
            plan_page_action(true, Some(Lang::En), Lang::Zh),
            PageAction::Rebuild
        );
        assert_eq!(plan_page_action(true, None, Lang::En), PageAction::Rebuild);
    }

    #[derive(Default)]
    struct MockSettingsRuntime {
        next_id: u32,
        fail_row_after: Option<usize>,
        created_titles: Vec<String>,
        destroyed_pages: Vec<u32>,
        tab_labels: Vec<String>,
        section_labels: Vec<String>,
        row_labels: Vec<String>,
        list_options: Vec<Vec<String>>,
    }

    impl MockSettingsRuntime {
        fn alloc(&mut self) -> u32 {
            self.next_id += 1;
            self.next_id
        }

        fn api(&mut self) -> SettingsPagesApi {
            SettingsPagesApi {
                ctx: (&raw mut *self).cast::<c_void>(),
                page_create: mock_page_create,
                page_destroy: mock_page_destroy,
                tab_add: mock_tab_add,
                section_add: mock_section_add,
                row_add: mock_row_add,
                row_set_int: mock_row_set_int,
                row_poll: mock_row_poll,
                page_open: mock_page_open,
                page_is_open: mock_page_is_open,
            }
        }
    }

    unsafe extern "C" fn mock_page_create(
        ctx: *mut c_void,
        title: *const c_char,
        out_id: *mut u32,
    ) -> i32 {
        // SAFETY: `ctx`, `title`, and `out_id` come from our unit-test `MockSettingsRuntime`.
        unsafe {
            let rt = &mut *ctx.cast::<MockSettingsRuntime>();
            rt.created_titles
                .push(CStr::from_ptr(title).to_string_lossy().into_owned());
            *out_id = rt.alloc();
        }
        VISE_OK
    }

    unsafe extern "C" fn mock_page_destroy(ctx: *mut c_void, page_id: u32) -> i32 {
        // SAFETY: `ctx` points to the live unit-test `MockSettingsRuntime`.
        unsafe {
            let rt = &mut *ctx.cast::<MockSettingsRuntime>();
            rt.destroyed_pages.push(page_id);
        }
        VISE_OK
    }

    unsafe extern "C" fn mock_tab_add(
        ctx: *mut c_void,
        _page_id: u32,
        label: *const c_char,
        out_id: *mut u32,
    ) -> i32 {
        // SAFETY: `ctx`, `label`, and `out_id` come from our unit-test `MockSettingsRuntime`.
        unsafe {
            let rt = &mut *ctx.cast::<MockSettingsRuntime>();
            rt.tab_labels
                .push(CStr::from_ptr(label).to_string_lossy().into_owned());
            *out_id = rt.alloc();
        }
        VISE_OK
    }

    unsafe extern "C" fn mock_section_add(
        ctx: *mut c_void,
        _tab_id: u32,
        label: *const c_char,
        out_id: *mut u32,
    ) -> i32 {
        // SAFETY: `ctx`, `label`, and `out_id` come from our unit-test `MockSettingsRuntime`.
        unsafe {
            let rt = &mut *ctx.cast::<MockSettingsRuntime>();
            rt.section_labels
                .push(CStr::from_ptr(label).to_string_lossy().into_owned());
            *out_id = rt.alloc();
        }
        VISE_OK
    }

    unsafe extern "C" fn mock_row_add(
        ctx: *mut c_void,
        _section_id: u32,
        desc: *const ViseGameUiSettingsRowDesc,
        out_id: *mut u32,
    ) -> i32 {
        // SAFETY: `ctx`, `desc`, and `out_id` come from our unit-test `MockSettingsRuntime`.
        unsafe {
            let rt = &mut *ctx.cast::<MockSettingsRuntime>();
            if rt.fail_row_after.is_some_and(|n| rt.row_labels.len() >= n) {
                return -1;
            }
            let d = &*desc;
            rt.row_labels
                .push(CStr::from_ptr(d.label).to_string_lossy().into_owned());
            if d.kind == VISE_SETTINGS_ROW_LIST && !d.options.is_null() {
                let raw = std::slice::from_raw_parts(d.options, d.option_count as usize);
                let opts = raw
                    .iter()
                    .map(|p| CStr::from_ptr(*p).to_string_lossy().into_owned())
                    .collect();
                rt.list_options.push(opts);
            }
            *out_id = rt.alloc();
        }
        VISE_OK
    }

    unsafe extern "C" fn mock_row_set_int(_ctx: *mut c_void, _row_id: u32, _val: i32) -> i32 {
        VISE_OK
    }

    unsafe extern "C" fn mock_row_poll(
        _ctx: *mut c_void,
        _row_id: u32,
        _val: *mut i32,
        _fval: *mut f32,
        _changed: *mut i32,
    ) -> i32 {
        VISE_OK
    }

    unsafe extern "C" fn mock_page_open(_ctx: *mut c_void, _page_id: u32) -> i32 {
        VISE_OK
    }

    unsafe extern "C" fn mock_page_is_open(
        _ctx: *mut c_void,
        _page_id: u32,
        out_open: *mut i32,
    ) -> i32 {
        // SAFETY: `out_open` is a valid stack pointer in tests.
        unsafe {
            *out_open = 0;
        }
        VISE_OK
    }

    fn default_snap() -> LiveConfigSnapshot {
        LiveConfigSnapshot {
            save_before_quit: true,
            skip_confirmation: false,
            native_alert: true,
            alert_background_random: true,
            alert_background: 2,
            language: None,
            check_updates: true,
            warn_outdated_vise: true,
        }
    }

    #[test]
    fn controller_destroys_and_rebuilds_page_when_language_changes() {
        let mut rt = MockSettingsRuntime::default();
        let api = rt.api();
        let mut state = ControllerState {
            handles: None,
            built_lang: None,
            opened_at: None,
            seen_open: false,
        };
        let snap = default_snap();

        let first = ensure_page_for_lang(&mut state, snap, Lang::En, || Some(api)).unwrap();
        assert_eq!(state.built_lang, Some(Lang::En));
        assert!(rt.destroyed_pages.is_empty());

        let reused = ensure_page_for_lang(&mut state, snap, Lang::En, || None).unwrap();
        assert_eq!(reused.page_id, first.page_id);
        assert!(rt.destroyed_pages.is_empty());

        let rebuilt = ensure_page_for_lang(&mut state, snap, Lang::Zh, || None).unwrap();
        assert_ne!(rebuilt.page_id, first.page_id);
        assert_eq!(state.built_lang, Some(Lang::Zh));
        assert_eq!(rt.destroyed_pages, vec![first.page_id]);

        assert!(destroy_existing_page(&mut state).is_some());
        assert!(state.handles.is_none());
        assert_eq!(state.built_lang, None);
        assert_eq!(rt.destroyed_pages, vec![first.page_id, rebuilt.page_id]);
    }

    #[test]
    fn build_page_passes_localized_labels_and_options_to_vise() {
        let mut rt = MockSettingsRuntime::default();
        let api = rt.api();
        let snap = default_snap();

        assert!(build_page(api, snap, Lang::En).is_some());
        assert!(build_page(api, snap, Lang::Zh).is_some());
        assert_eq!(rt.created_titles, vec!["Native Quit", "Native Quit"]);
        assert_eq!(
            rt.tab_labels,
            vec!["Quit & Alert", "Options", "退出与提示", "选项"]
        );
        assert_eq!(rt.row_labels.len(), 16);
        assert_eq!(rt.list_options[0][0], "Picture 1");
        assert_eq!(rt.list_options[1][0], "Auto (Follow Game)");
        assert_eq!(rt.list_options[2][0], "图片 1");
        assert_eq!(rt.list_options[3][0], "自动（跟随游戏）");
    }

    #[test]
    fn partial_rebuild_failure_destroys_partial_page_and_clears_state() {
        let mut rt = MockSettingsRuntime {
            fail_row_after: Some(2),
            ..Default::default()
        };
        let api = rt.api();
        let mut state = ControllerState {
            handles: None,
            built_lang: None,
            opened_at: None,
            seen_open: false,
        };
        let built = ensure_page_for_lang(&mut state, default_snap(), Lang::Ja, || Some(api));
        assert!(built.is_none());
        assert!(state.handles.is_none());
        assert_eq!(state.built_lang, None);
        assert_eq!(rt.destroyed_pages.len(), 1);
    }

    #[test]
    fn picking_static_background_disables_randomize_and_restore_all_keeps_it_on() {
        // List indices 0..=5 map cleanly to pictures 1..=6 (no "None" option).
        for pic in 1..=6u8 {
            let idx = bg_to_list_index(pic);
            assert_eq!(list_index_to_bg(idx), pic);
        }
        assert_eq!(bg_to_list_index(0), 0);
        // User picks Picture 4 (index 3) while Randomize is On -> turns Randomize Off and syncs toggle.
        assert_eq!(
            reconcile_background_pair(true, 2, 1, false, 3, true),
            (false, 4, Some(0))
        );
        // User toggles Randomize back On -> keeps stored static background untouched.
        assert_eq!(
            reconcile_background_pair(false, 4, 1, true, 3, false),
            (true, 4, None)
        );
        // Restore All changes both rows back to defaults (random=On, Picture 2 = index 1) -> Randomize wins.
        assert_eq!(
            reconcile_background_pair(false, 5, 1, true, 1, true),
            (true, 2, None)
        );
        // Out-of-range indices clamp cleanly to 1..=20.
        assert_eq!(
            reconcile_background_pair(false, 2, 0, false, 99, true),
            (false, 20, None)
        );
        assert_eq!(
            reconcile_background_pair(false, 2, 0, false, -5, true),
            (false, 1, None)
        );
    }

    #[test]
    fn settings_pages_api_rejects_short_buffers() {
        let short = [0u8; 64];
        assert!(SettingsPagesApi::from_raw_bytes(&short).is_none());
    }
}
