//! AppKit adapter. Compiled out on Windows/Linux, which retain in-window menus.
//! Native objects and their unretained target/delegate live on the main thread.
#[cfg(target_os = "macos")]
#[path = "native_menu_titles.rs"]
mod titles;
#[cfg(target_os = "macos")]
mod mac {
    use super::titles;
    use crate::app_menu::{Action, Entry, Item, Menu};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, ProtocolObject};
    use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability, sel};
    use objc2_app_kit::{
        NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEvent,
        NSEventModifierFlags, NSMenu, NSMenuDelegate, NSMenuItem,
    };
    use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString};
    use std::ffi::c_void;
    use std::{
        cell::{Cell, RefCell},
        collections::{HashMap, HashSet},
        sync::{
            Mutex, OnceLock,
            atomic::{AtomicUsize, Ordering},
        },
    };
    static CONTEXT: OnceLock<eframe::egui::Context> = OnceLock::new();
    static ACTIONS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    static TRACKING: AtomicUsize = AtomicUsize::new(0);
    /// What a panicking menu callback left for the status line (`guarded`).
    static MENU_ERROR: Mutex<Option<String>> = Mutex::new(None);
    thread_local! {
        /// #1128: entries (by tag) whose key equivalent only shows the
        /// input map's shortcut, with that key and its modifiers. AppKit
        /// must never run them: the key goes to egui's mode- and
        /// focus-aware input map. #1990: AppKit ran one anyway from a
        /// nested submenu (Geometry > Duplicate > Duplicate Hierarchy took
        /// Cmd+D from Reset Tool Attributes in Polygon mode), so the key is
        /// set on the item only while its menu is open (`show_display_keys`),
        /// where it is drawn, and is never there for a key press to match.
        static DISPLAY_KEYS: RefCell<HashMap<isize, (String, NSEventModifierFlags)>> =
            RefCell::new(HashMap::new());
        /// The tag of the entry `native_key_equivalent` last matched, for
        /// the action AppKit sends next with the menu as its sender.
        static KEY_MATCH: Cell<Option<isize>> = const { Cell::new(None) };
    }
    fn repaint() {
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }
    declare_class!(
        struct MenuTarget;
        // SAFETY: NSObject has no extra subclass invariants. This target is
        // allocated, retained and called exclusively on AppKit's main thread.
        unsafe impl ClassType for MenuTarget {
            type Super = NSObject;
            type Mutability = mutability::MainThreadOnly;
            const NAME: &'static str = "OperandiRustMenuTarget";
        }
        impl DeclaredClass for MenuTarget {
            type Ivars = ();
        }
        unsafe impl NSObjectProtocol for MenuTarget {}
        unsafe impl MenuTarget {
            /// Every NSMenuItem we make, and AppKit's key-equivalent path,
            /// send this. `sender` is an NSMenuItem for a click, but when
            /// our delegate answered a key press (#1128) AppKit sends the
            /// menu itself, which has no `tag`: asking it for one raised an
            /// Objective-C exception that aborted the app (Cmd-S crash,
            /// 12-13). So the sender is never messaged unless it is a menu
            /// item; a key press uses the entry `native_key_equivalent`
            /// matched.
            #[method(operandiMenuAction:)]
            fn action(&self, sender: Option<&AnyObject>) {
                guarded("menu action", (), || queue_action(sender));
                repaint();
            }
            /// NSMenuDelegate's optional menuHasKeyEquivalent (declared
            /// here: objc2-app-kit 0.2 doesn't list it). #1128: AppKit
            /// asks each of our menus which entry a key press runs. Only
            /// real key equivalents (File's ⌘S and the like) answer;
            /// display-only ones never do, so their keys reach the window
            /// and the input map.
            #[method(menuHasKeyEquivalent:forEvent:target:action:)]
            unsafe fn has_key_equivalent(
                &self,
                menu: &NSMenu,
                event: &NSEvent,
                target: *mut *mut AnyObject,
                // A `SEL *`; objc2 0.5 can't encode `*mut Sel` itself.
                action: *mut *const c_void,
            ) -> Bool {
                // SAFETY: AppKit calls this on the main thread with live
                // menu and event objects and writable out-pointers.
                let matched = guarded("menu key", false, || unsafe {
                    native_key_equivalent(menu, event, target, action)
                });
                Bool::new(matched)
            }
        }
        unsafe impl NSMenuDelegate for MenuTarget {
            #[method(menuWillOpen:)]
            unsafe fn menu_will_open(&self, menu: &NSMenu) {
                guarded("menu open", (), || {
                    TRACKING.fetch_add(1, Ordering::AcqRel);
                    show_display_keys(menu, true);
                });
                repaint();
            }
            #[method(menuDidClose:)]
            unsafe fn menu_did_close(&self, menu: &NSMenu) {
                guarded("menu close", (), || {
                    show_display_keys(menu, false);
                    let _ = TRACKING.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                        Some(n.saturating_sub(1))
                    });
                });
                repaint();
            }
        }
    );
    /// Runs one AppKit callback body. Our callbacks are `extern "C"`: a
    /// Rust panic escaping one can't unwind into AppKit and aborts the
    /// app, losing unsaved work. A panic here is caught instead, the
    /// callback answers `fallback`, and the next frame shows a status
    /// message (`take_error`); the panic hook still writes a crash file.
    fn guarded<T>(what: &str, fallback: T, body: impl FnOnce() -> T) -> T {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
            Ok(value) => value,
            Err(_) => {
                if let Ok(mut error) = MENU_ERROR.lock() {
                    *error = Some(format!(
                        "A {what} failed inside Operandi and was skipped. Please save your work and report it (Help > Report Bug)."
                    ));
                }
                repaint();
                fallback
            }
        }
    }
    /// True when `object`'s class is NSMenuItem or a subclass of it.
    /// Reads the class from the runtime; `object` is never messaged.
    fn is_menu_item(object: &AnyObject) -> bool {
        let wanted = NSMenuItem::class();
        let mut class = Some(object.class());
        while let Some(current) = class {
            if std::ptr::eq(current, wanted) {
                return true;
            }
            class = current.superclass();
        }
        false
    }
    /// Queues the entry `sender` (or the last key match) stands for.
    fn queue_action(sender: Option<&AnyObject>) {
        let key_match = KEY_MATCH.with(Cell::take);
        let tag = match sender {
            Some(sender) if is_menu_item(sender) => {
                // SAFETY: `sender`'s class is NSMenuItem or a subclass,
                // checked above, so this is a live NSMenuItem on the main
                // thread; `tag` is a documented NSInteger getter.
                let item = unsafe { &*(sender as *const AnyObject).cast::<NSMenuItem>() };
                unsafe { item.tag() }
            }
            _ => match key_match {
                Some(tag) => tag,
                None => return,
            },
        };
        // The tag is a checked, nonnegative index, never a Rust pointer.
        if let Ok(id) = usize::try_from(tag)
            && let Ok(mut actions) = ACTIONS.lock()
            && actions.len() < 64
        {
            actions.push(id);
        }
    }
    /// The status message for a menu callback that panicked, once.
    pub fn take_error() -> Option<String> {
        MENU_ERROR.lock().ok().and_then(|mut error| error.take())
    }
    /// The modifier keys AppKit compares for key equivalents.
    fn chord_flags(flags: NSEventModifierFlags) -> NSEventModifierFlags {
        flags
            & (NSEventModifierFlags::NSEventModifierFlagShift
                | NSEventModifierFlags::NSEventModifierFlagControl
                | NSEventModifierFlags::NSEventModifierFlagOption
                | NSEventModifierFlags::NSEventModifierFlagCommand)
    }
    /// The enabled real key equivalent in `menu` that `event` presses:
    /// writes its target and action and returns true. Display-only
    /// entries (#1128) and submenus are skipped (AppKit asks submenus
    /// itself).
    ///
    /// # Safety
    /// Main thread; `target` and `action` are AppKit's writable
    /// out-pointers for this call.
    unsafe fn native_key_equivalent(
        menu: &NSMenu,
        event: &NSEvent,
        target: *mut *mut AnyObject,
        action: *mut *const c_void,
    ) -> bool {
        // SAFETY: main-thread reads of retained AppKit objects.
        let (pressed, flags) = unsafe {
            let Some(pressed) = event.charactersIgnoringModifiers() else {
                return false;
            };
            (
                pressed.to_string().to_lowercase(),
                chord_flags(event.modifierFlags()),
            )
        };
        let display_only: HashSet<isize> =
            DISPLAY_KEYS.with(|d| d.borrow().keys().copied().collect());
        // SAFETY: as above; the out-pointers are written only on a match.
        unsafe {
            for item in menu.itemArray().iter() {
                let key = item.keyEquivalent().to_string();
                if key.is_empty()
                    || !item.isEnabled()
                    || item.hasSubmenu()
                    || display_only.contains(&item.tag())
                {
                    continue;
                }
                let mut wanted = chord_flags(item.keyEquivalentModifierMask());
                // An upper-case key equivalent ("S") means Shift too.
                if key.chars().any(char::is_uppercase) {
                    wanted |= NSEventModifierFlags::NSEventModifierFlagShift;
                }
                if key.to_lowercase() != pressed || wanted != flags {
                    continue;
                }
                let Some(selector) = item.action() else {
                    continue;
                };
                if !target.is_null() {
                    *target = item
                        .target()
                        .map_or(std::ptr::null_mut(), |t| Retained::as_ptr(&t).cast_mut());
                }
                if !action.is_null() {
                    *action = selector.as_ptr().cast();
                }
                // AppKit sends the action with the menu as sender, not
                // this item: remember which entry it is (`queue_action`).
                KEY_MATCH.with(|m| m.set(Some(item.tag())));
                return true;
            }
        }
        false
    }
    /// The AppKit modifier mask for `mods`.
    fn modifier_mask(mods: crate::menu_shortcut_text::MacModifiers) -> NSEventModifierFlags {
        let mut mask = NSEventModifierFlags::empty();
        for (on, flag) in [
            (
                mods.control,
                NSEventModifierFlags::NSEventModifierFlagControl,
            ),
            (mods.option, NSEventModifierFlags::NSEventModifierFlagOption),
            (mods.shift, NSEventModifierFlags::NSEventModifierFlagShift),
            (
                mods.command,
                NSEventModifierFlags::NSEventModifierFlagCommand,
            ),
        ] {
            if on {
                mask |= flag;
            }
        }
        mask
    }
    /// #1128: the input-map shortcut AppKit can draw in its own column for
    /// `item`; `None` for entries with a real key equivalent, or a
    /// shortcut only the title can show.
    fn display_key(item: &Item) -> Option<(String, crate::menu_shortcut_text::MacModifiers)> {
        let (_, shortcut) = crate::menu_shortcut_text::split(&item.title);
        if !item.command_key.is_empty() || shortcut.is_empty() {
            return None;
        }
        crate::menu_shortcut_text::mac_display_equivalent(shortcut)
    }
    struct State {
        // NSMenuItem targets / NSMenu delegates are unretained: keep the target
        // alive at least as long as NSApplication's retained menu tree.
        _target: Retained<MenuTarget>,
        leaves: Vec<(Retained<NSMenuItem>, Action)>,
        model: Vec<Menu>,
        /// The menu bar, to rebuild the model's menus in when their shape
        /// changes (menus as forms: live lists, edited forms).
        main: Retained<NSMenu>,
        /// Leaves of the app menu (About, Preferences…), which a rebuild keeps.
        app_leaves: usize,
        /// What each app-menu command entry (by tag) was last set to:
        /// enabled, tooltip, key equivalent.
        app_items: HashMap<isize, (bool, Option<String>, String)>,
    }
    thread_local! {static STATE:RefCell<Option<State>>=const{RefCell::new(None)};}
    pub fn installed() -> bool {
        STATE.with(|state| state.borrow().is_some())
    }
    pub fn tracking() -> bool {
        TRACKING.load(Ordering::Acquire) > 0
    }
    /// Where `menu`'s shortcut column ends (#88; titles.rs).
    fn tab_stop(menu: &Menu) -> f64 {
        titles::tab_stop(menu.entries.iter().filter_map(|e| match e {
            // Shortcuts AppKit draws itself (#1128) take no room here.
            Entry::Item(item) if display_key(item).is_some() => {
                Some((crate::menu_shortcut_text::split(&item.title).0, ""))
            }
            Entry::Item(item) => Some(crate::menu_shortcut_text::split(&item.title)),
            Entry::Submenu(sub) => Some((sub.title.as_str(), "")),
            Entry::Separator => None,
        }))
    }
    /// The model's leaves in `Menu::leaves` order, each with its menu's
    /// shortcut column.
    fn leaves_with_tabs<'a>(menu: &'a Menu, out: &mut Vec<(&'a Item, f64)>) {
        let tab = tab_stop(menu);
        for entry in &menu.entries {
            match entry {
                Entry::Item(item) => out.push((item, tab)),
                Entry::Submenu(sub) => leaves_with_tabs(sub, out),
                Entry::Separator => {}
            }
        }
    }
    fn apply(native: &NSMenuItem, item: &Item, tab: f64) {
        // SAFETY: main-thread retained NSMenuItem, bounded owned NSString and
        // documented BOOL/NSInteger AppKit setters; no borrowed data escapes.
        unsafe {
            // #88: the shortcut right-aligned, no brackets. #1128: where
            // AppKit can draw it, it is a display-only key equivalent, so
            // every menu's shortcuts share File's column and style.
            let (label, shortcut) = crate::menu_shortcut_text::split(&item.title);
            let display = display_key(item);
            let shortcut = if display.is_some() { "" } else { shortcut };
            titles::set_title(native, label, shortcut, tab, item.enabled);
            native.setEnabled(item.enabled);
            // A greyed entry says why on hover (unavailable.rs).
            native.setToolTip(item.why.as_deref().map(NSString::from_str).as_deref());
            native.setState(if item.checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            let tag = native.tag();
            DISPLAY_KEYS.with(|d| {
                let mut d = d.borrow_mut();
                match &display {
                    Some((key, mods)) => d.insert(tag, (key.clone(), modifier_mask(*mods))),
                    None => d.remove(&tag),
                }
            });
            match display {
                // #1990: drawn only while its menu is open
                // (`show_display_keys`); `sync` never runs then.
                Some(_) => native.setKeyEquivalent(&NSString::from_str("")),
                None => {
                    native.setKeyEquivalent(&NSString::from_str(&item.command_key));
                    native.setKeyEquivalentModifierMask(
                        NSEventModifierFlags::NSEventModifierFlagCommand,
                    );
                }
            }
        }
    }
    /// #1990: puts the display-only shortcuts on `menu`'s own entries
    /// while it is open (`show`), so AppKit draws them in its column, and
    /// takes them off again when it closes, so no key press can match them
    /// (the input map runs those keys, in the modes where they work).
    /// Submenus do this themselves when they open.
    fn show_display_keys(menu: &NSMenu, show: bool) {
        let keys = DISPLAY_KEYS.with(|d| d.borrow().clone());
        // SAFETY: main-thread AppKit calls on the open menu's retained
        // items; owned NSStrings; plain NSInteger/flag setters.
        unsafe {
            for item in menu.itemArray().iter() {
                if item.action() != Some(sel!(operandiMenuAction:)) {
                    continue;
                }
                let Some((key, mask)) = keys.get(&item.tag()) else {
                    continue;
                };
                let key = if show { key.as_str() } else { "" };
                item.setKeyEquivalent(&NSString::from_str(key));
                item.setKeyEquivalentModifierMask(*mask);
            }
        }
    }
    fn build(
        mtm: MainThreadMarker,
        model: &Menu,
        target: &MenuTarget,
        leaves: &mut Vec<(Retained<NSMenuItem>, Action)>,
    ) -> Retained<NSMenu> {
        // SAFETY: AppKit APIs below are confined to its main thread. Each menu
        // retains its items/submenus. STATE retains the shared target/delegate.
        unsafe {
            let menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(&model.title));
            menu.setAutoenablesItems(false);
            menu.setDelegate(Some(ProtocolObject::from_ref(target)));
            let tab = tab_stop(model);
            for entry in &model.entries {
                match entry {
                    Entry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
                    Entry::Submenu(sub) => {
                        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                            mtm.alloc(),
                            &NSString::from_str(&sub.title),
                            None,
                            &NSString::from_str(""),
                        );
                        item.setSubmenu(Some(&build(mtm, sub, target, leaves)));
                        menu.addItem(&item);
                    }
                    Entry::Item(model) => {
                        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                            mtm.alloc(),
                            &NSString::from_str(&model.title),
                            Some(sel!(operandiMenuAction:)),
                            &NSString::from_str(&model.command_key),
                        );
                        item.setTarget(Some(target));
                        item.setTag(leaves.len() as isize);
                        apply(&item, model, tab);
                        menu.addItem(&item);
                        leaves.push((item, model.action));
                    }
                }
            }
            menu
        }
    }
    /// Adds the model's menus to the bar after the app menu.
    fn add_menus(
        mtm: MainThreadMarker,
        main: &NSMenu,
        model: &[Menu],
        target: &MenuTarget,
        leaves: &mut Vec<(Retained<NSMenuItem>, Action)>,
    ) {
        // SAFETY: main-thread AppKit calls on the retained menu bar; each
        // item retains its submenu.
        unsafe {
            for menu in model {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    mtm.alloc(),
                    &NSString::from_str(&menu.title),
                    None,
                    &NSString::from_str(""),
                );
                item.setSubmenu(Some(&build(mtm, menu, target, leaves)));
                main.addItem(&item);
            }
        }
    }
    pub fn install(ctx: eframe::egui::Context, model: Vec<Menu>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if installed() {
            return;
        }
        let _ = CONTEXT.set(ctx);
        // SAFETY: NSObject init on a newly allocated main-thread target; the
        // returned +1 object is retained by STATE before this function returns.
        let target: Retained<MenuTarget> =
            unsafe { msg_send_id![super(mtm.alloc::<MenuTarget>().set_ivars(())), init] };
        let app = NSApplication::sharedApplication(mtm);
        let mut leaves = Vec::new();
        // SAFETY: only the running application's owned menu tree is modified.
        // Preserve winit's original application submenu (About/Services/Hide/
        // Quit), including the existing graceful-termination adapter.
        unsafe {
            let main = NSMenu::new(mtm);
            let application_item = app.mainMenu().and_then(|old| {
                let item = old.itemAtIndex(0)?;
                old.removeItemAtIndex(0);
                Some(item)
            });
            if let Some(item) = application_item {
                if let Some(menu) = item.submenu() {
                    let mut about_at = None;
                    for entry in menu.itemArray().iter() {
                        let title = match entry.action() {
                            Some(action) if action == sel!(orderFrontStandardAboutPanel:) => {
                                // Our own About window (about.rs) replaces
                                // AppKit's standard panel. Its leaf sits
                                // before the model's, which `sync` allows.
                                entry.setAction(Some(sel!(operandiMenuAction:)));
                                entry.setTarget(Some(&target));
                                entry.setTag(leaves.len() as isize);
                                leaves.push((entry.retain(), Action::About));
                                about_at = Some(menu.indexOfItem(entry));
                                Some("About Operandi")
                            }
                            Some(action) if action == sel!(hide:) => Some("Hide Operandi"),
                            Some(action) if action == sel!(terminate:) => Some("Quit Operandi"),
                            _ => None,
                        };
                        if let Some(title) = title {
                            entry.setTitle(&NSString::from_str(title));
                        }
                    }
                    // #67: Preferences… in the Mac's usual place, About,
                    // a separator, then Preferences (winit's own separator
                    // follows, before Services). It runs the same line as
                    // Edit > Preferences…, which stays. `sync` keeps its
                    // greying and key equivalent current.
                    let at = about_at.map_or(0, |at| at + 1);
                    menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), at);
                    let preferences = NSMenuItem::initWithTitle_action_keyEquivalent(
                        mtm.alloc(),
                        &NSString::from_str(PREFERENCES_TITLE),
                        Some(sel!(operandiMenuAction:)),
                        &NSString::from_str(""),
                    );
                    preferences.setTarget(Some(&target));
                    preferences.setTag(leaves.len() as isize);
                    menu.insertItem_atIndex(&preferences, at + 1);
                    leaves.push((
                        preferences,
                        crate::app_menu::line_action(crate::app_menu::PREFERENCES_LINE),
                    ));
                }
                main.addItem(&item);
            } else {
                let fallback = Menu {
                    id: String::new(),
                    title: "Operandi".into(),
                    entries: vec![Entry::Item(Item {
                        action: Action::Close,
                        title: "Quit Operandi".into(),
                        enabled: true,
                        why: None,
                        checked: false,
                        command_key: "q".into(),
                    })],
                };
                let item = NSMenuItem::new(mtm);
                item.setSubmenu(Some(&build(mtm, &fallback, &target, &mut leaves)));
                main.addItem(&item);
            }
            let app_leaves = leaves.len();
            add_menus(mtm, &main, &model, &target, &mut leaves);
            app.setMainMenu(Some(&main));
            STATE.with(|state| {
                *state.borrow_mut() = Some(State {
                    _target: target,
                    leaves,
                    model,
                    main,
                    app_leaves,
                    app_items: HashMap::new(),
                })
            });
        }
    }
    /// The app menu's Preferences… entry: what the window it opens is
    /// called (#1234).
    const PREFERENCES_TITLE: &str = "Preferences…";

    /// macOS 13 and later rename an app menu entry titled "Preferences…"
    /// to "Settings…" by themselves, though the window it opens is called
    /// Preferences (#1234). Put the title back whenever that happened.
    fn keep_preferences_title(item: &NSMenuItem) {
        // SAFETY: main-thread retained NSMenuItem and an owned NSString.
        unsafe {
            if item.title().to_string() != PREFERENCES_TITLE {
                item.setTitle(&NSString::from_str(PREFERENCES_TITLE));
            }
        }
    }
    /// Brings the app menu's command entries (Preferences…) up to date:
    /// greyed when the same line is greyed in the model's menus, with
    /// `preferences_key` as its key equivalent.
    fn sync_app_leaves(state: &mut State, model: &[Menu], preferences_key: &str) {
        for (native, action) in &state.leaves[..state.app_leaves] {
            if !matches!(action, Action::Line(_)) {
                continue;
            }
            keep_preferences_title(native);
            let item = model
                .iter()
                .flat_map(Menu::leaves)
                .find(|i| i.action == *action);
            let enabled = item.is_some_and(|i| i.enabled);
            let why = item.and_then(|i| i.why.clone());
            let wanted = (enabled, why, preferences_key.to_owned());
            // SAFETY: main-thread retained NSMenuItem and owned NSStrings,
            // as in `apply`; the tag is a plain NSInteger.
            let tag = unsafe { native.tag() };
            if state.app_items.get(&tag) == Some(&wanted) {
                continue;
            }
            // SAFETY: as above.
            unsafe {
                native.setEnabled(wanted.0);
                native.setToolTip(wanted.1.as_deref().map(NSString::from_str).as_deref());
                native.setKeyEquivalent(&NSString::from_str(&wanted.2));
            }
            state.app_items.insert(tag, wanted);
        }
    }
    pub fn sync(model: Vec<Menu>, preferences_key: &str) {
        if tracking() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let Some(state) = state.as_mut() else {
                return;
            };
            sync_app_leaves(state, &model, preferences_key);
            if state.model == model {
                return;
            }
            // Same shape (menus, submenu titles, separators, each entry's
            // action): only titles, ticks, greying and keys change, so the
            // native items are updated where they are. IDs stay stable.
            if crate::app_menu::same_shape(&state.model, &model) {
                let mut items = Vec::new();
                for menu in &model {
                    leaves_with_tabs(menu, &mut items);
                }
                let offset = state.app_leaves;
                for ((native, _), (item, tab)) in state.leaves[offset..].iter().zip(items) {
                    apply(native, item, tab);
                }
                state.model = model;
                return;
            }
            // The shape changed (a live list grew, a form was edited):
            // rebuild the model's menus, never while a menu is open.
            // SAFETY: main-thread AppKit calls on the retained menu bar;
            // the app menu (index 0) and its leaves stay.
            unsafe {
                while state.main.numberOfItems() > 1 {
                    state.main.removeItemAtIndex(state.main.numberOfItems() - 1);
                }
            }
            state.leaves.truncate(state.app_leaves);
            add_menus(mtm, &state.main, &model, &state._target, &mut state.leaves);
            state.model = model;
        });
    }
    pub fn take_actions() -> Vec<Action> {
        let ids = ACTIONS
            .lock()
            .map(|mut actions| std::mem::take(&mut *actions))
            .unwrap_or_default();
        STATE.with(|state| {
            let state = state.borrow();
            let Some(state) = state.as_ref() else {
                return Vec::new();
            };
            ids.into_iter()
                .filter_map(|id| state.leaves.get(id).map(|(_, action)| *action))
                .collect()
        })
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        /// Cmd-S crash (12-13): a key press answered by our delegate
        /// arrives with a sender that isn't a menu item. It must queue the
        /// matched entry without messaging the sender.
        #[test]
        fn a_key_press_with_a_non_item_sender_queues_the_matched_entry() {
            let sender = NSObject::new();
            assert!(!is_menu_item(&sender));
            ACTIONS.lock().unwrap().clear();
            KEY_MATCH.with(|m| m.set(Some(7)));
            queue_action(Some(&sender));
            assert_eq!(*ACTIONS.lock().unwrap(), vec![7]);
            // The match is used once; a stray later send queues nothing.
            queue_action(Some(&sender));
            queue_action(None);
            assert_eq!(std::mem::take(&mut *ACTIONS.lock().unwrap()), vec![7]);
        }
        #[test]
        fn a_panicking_callback_answers_its_fallback_and_leaves_a_message() {
            let answer = guarded("menu test", false, || panic!("test panic"));
            assert!(!answer);
            assert!(take_error().is_some_and(|m| m.contains("menu test")));
            assert!(take_error().is_none());
        }
    }
}
#[cfg(target_os = "macos")]
pub use mac::{install, installed, sync, take_actions, take_error, tracking};
#[cfg(not(target_os = "macos"))]
pub fn installed() -> bool {
    false
}
#[cfg(not(target_os = "macos"))]
pub fn tracking() -> bool {
    false
}
#[cfg(not(target_os = "macos"))]
pub fn install(_: eframe::egui::Context, _: Vec<crate::app_menu::Menu>) {}
#[cfg(not(target_os = "macos"))]
pub fn sync(_: Vec<crate::app_menu::Menu>, _: &str) {}
#[cfg(not(target_os = "macos"))]
pub fn take_actions() -> Vec<crate::app_menu::Action> {
    vec![]
}
#[cfg(not(target_os = "macos"))]
pub fn take_error() -> Option<String> {
    None
}
