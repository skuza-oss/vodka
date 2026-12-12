//! Keep the Windows IME off the focused game window, without changing the
//! keyboard layout or the IME state of another window/application.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmAssociateContext(hwnd: HWND, context: *mut c_void) -> *mut c_void;
}

thread_local! {
    static CONTEXTS: RefCell<Contexts> = RefCell::new(Contexts::default());
}

#[derive(Default)]
struct Contexts {
    // None reserves a window during the Win32 call, which can send messages
    // synchronously. Never borrow the state across that call.
    saved: BTreeMap<usize, Option<usize>>,
}

fn scope(
    enabled: bool,
    window: usize,
    shown: bool,
    foreground: usize,
    focus: usize,
    owner: u32,
    thread: u32,
) -> bool {
    enabled && window != 0 && shown && foreground == window && focus == window && owner == thread
}

fn update(
    contexts: &RefCell<Contexts>,
    window: usize,
    detach: bool,
    restore: bool,
    mut associate: impl FnMut(usize) -> usize,
) {
    if restore {
        let previous = contexts
            .borrow_mut()
            .saved
            .get_mut(&window)
            .and_then(Option::take);
        if let Some(previous) = previous {
            let _ = associate(previous);
        }
        contexts.borrow_mut().saved.remove(&window);
    } else if detach {
        if contexts.borrow().saved.contains_key(&window) {
            return;
        }
        contexts.borrow_mut().saved.insert(window, None);
        let previous = associate(0);
        let lost_focus = {
            let mut contexts = contexts.borrow_mut();
            if let Some(saved) = contexts.saved.get_mut(&window) {
                *saved = Some(previous);
                false
            } else {
                true
            }
        };
        if lost_focus {
            let _ = associate(previous);
        }
    }
}

pub(super) fn window_message(hwnd: HWND, message: u32) {
    if hwnd.is_null() {
        return;
    }
    let window = hwnd as usize;
    let restore = matches!(message, wm::WM_KILLFOCUS | wm::WM_NCDESTROY);
    CONTEXTS.with(|contexts| {
        if !restore && contexts.borrow().saved.contains_key(&window) {
            return;
        }
        static ENABLED: OnceLock<bool> = OnceLock::new();
        let enabled = *ENABLED.get_or_init(|| {
            std::env::var("LARP_IME_DETACH")
                .ok()
                .as_deref()
                .map(str::trim)
                != Some("0")
        });
        let mut process = 0;
        // The GPU identifies the actual presentation window. The thread and
        // focus checks also exclude child edit controls and our other windows.
        let detach = !restore && larp_gpu::is_presentation_window(hwnd) && {
            // SAFETY: plain queries on the window's message-loop thread.
            let thread = unsafe { wm::GetWindowThreadProcessId(hwnd, &mut process) };
            scope(
                enabled,
                window,
                true,
                unsafe { wm::GetForegroundWindow() } as usize,
                unsafe { GetFocus() } as usize,
                thread,
                unsafe { GetCurrentThreadId() },
            )
        };
        update(contexts, window, detach, restore, |context| {
            // SAFETY: only the focused game window on its own thread is
            // detached; restore uses that window's original borrowed HIMC.
            (unsafe { ImmAssociateContext(hwnd, context as *mut c_void) }) as usize
        });
    });
}

#[cfg(test)]
mod tests {
    use super::{Contexts, scope, update};
    use std::cell::RefCell;

    #[test]
    fn ime_scope_excludes_background_child_foreign_thread_and_opt_out() {
        assert!(scope(true, 1, true, 1, 1, 7, 7));
        for (enabled, window, shown, foreground, focus, owner, thread) in [
            (false, 1, true, 1, 1, 7, 7),
            (true, 0, true, 0, 0, 7, 7),
            (true, 1, false, 1, 1, 7, 7),
            (true, 1, true, 2, 1, 7, 7),
            (true, 1, true, 1, 2, 7, 7),
            (true, 1, true, 1, 1, 8, 7),
        ] {
            assert!(!scope(
                enabled, window, shown, foreground, focus, owner, thread
            ));
        }
    }

    #[test]
    fn ime_repeats_preserve_original_context_and_focus_loss_restores_only_that_window() {
        let contexts = RefCell::new(Contexts::default());
        let current = RefCell::new(std::collections::BTreeMap::from([(1, 101), (2, 202)]));
        let calls = RefCell::new(Vec::new());
        let event = |window, detach, restore| {
            update(&contexts, window, detach, restore, |context| {
                calls.borrow_mut().push((window, context));
                current.borrow_mut().insert(window, context).unwrap()
            })
        };
        event(1, true, false);
        for _ in 0..20 {
            event(1, true, false); // Key-down repeats and raw mouse input.
            event(2, false, false); // Another application/window stays alone.
        }
        assert_eq!(
            *current.borrow(),
            std::collections::BTreeMap::from([(1, 0), (2, 202)])
        );
        event(1, false, true); // Alt-Tab or focus moves to a child edit control.
        event(1, false, true); // NCDESTROY after KILLFOCUS must not restore twice.
        assert_eq!(
            *current.borrow(),
            std::collections::BTreeMap::from([(1, 101), (2, 202)])
        );
        assert_eq!(*calls.borrow(), [(1, 0), (1, 101)]);
        event(1, true, false); // A later focus starts a new, reversible lease.
        event(1, false, true);
        assert_eq!(
            *current.borrow(),
            std::collections::BTreeMap::from([(1, 101), (2, 202)])
        );
    }

    #[test]
    fn ime_without_an_original_context_stays_unassociated_and_reentry_cannot_overwrite_it() {
        let contexts = RefCell::new(Contexts::default());
        update(&contexts, 1, true, false, |context| {
            assert_eq!(context, 0);
            update(&contexts, 1, true, false, |_| {
                panic!("recursive IME message must not detach twice")
            });
            0
        });
        update(&contexts, 1, false, true, |context| {
            assert_eq!(context, 0);
            update(&contexts, 1, true, false, |_| {
                panic!("restore must not detach recursively")
            });
            0
        });
        assert!(contexts.borrow().saved.is_empty());
    }

    #[test]
    fn ime_focus_loss_during_detach_does_not_leave_an_orphaned_context() {
        let contexts = RefCell::new(Contexts::default());
        let mut calls = Vec::new();
        update(&contexts, 1, true, false, |context| {
            calls.push(context);
            if context == 0 {
                update(&contexts, 1, false, true, |_| {
                    panic!("original context is still being borrowed")
                });
                101
            } else {
                0
            }
        });
        assert_eq!(calls, [0, 101]);
        assert!(contexts.borrow().saved.is_empty());
    }
}
