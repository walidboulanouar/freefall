//! Drive mode's clipboard paste for long typed text, OS-neutral.
//!
//! Typing goes one character per SendInput call with a 15 ms pause (public
//! #939: faster pacing corrupted text in Windows 11 Notepad), so a 1,000
//! character `type` line takes 15 s. Text of at least `--paste-over N`
//! characters (default [`PASTE_OVER_DEFAULT`], 0 turns it off) is pasted
//! instead, when the field is not a password field:
//!
//! 1. the clipboard is saved ([`Clipboard::save`]); anything that cannot be
//!    saved whole (a GDI handle, a format the owner fails to render, more
//!    than [`MAX_SAVED_BYTES`]) types the text instead, so the user's
//!    clipboard is never lost;
//! 2. the text goes on it with the formats that keep it out of clipboard
//!    history and cloud sync ([`Clipboard::put_private_text`]);
//! 3. the guards the typing path checks are checked again (`ready`: the
//!    same window in front, no user input, no held modifier, hooks alive);
//! 4. Ctrl+V goes out (`ctrl_v`, tagged like every agent input);
//! 5. a bounded wait lets the app read it (`wait`);
//! 6. the saved clipboard goes back. [`Restore`] puts it back on every path
//!    out, errors and panics included, and empties the clipboard when it
//!    cannot, so the agent's text never stays there.
//!
//! The brain's safety gate saw the whole text as a normal `type` line; how
//! it reaches the field changes nothing brain-side.

/// Text of at least this many characters is pasted in drive mode (`--paste-over`).
pub const PASTE_OVER_DEFAULT: usize = 40;

/// The most clipboard data a paste saves. A bigger clipboard (a large image)
/// types the text instead: the copy would cost that much memory.
pub const MAX_SAVED_BYTES: usize = 16 * 1024 * 1024;

/// Pauses, in milliseconds, between tries to open a clipboard another
/// program holds: about 0.3 s in all before the paste gives up and types.
pub const OPEN_BACKOFF_MS: [u64; 5] = [10, 20, 40, 80, 160];

/// Putting the user's clipboard back matters more than a paste: about 1.3 s
/// of tries before it gives up (and the clipboard is emptied).
pub const RESTORE_BACKOFF_MS: [u64; 7] = [10, 20, 40, 80, 160, 320, 640];

/// Whether drive mode pastes `text` instead of typing it: at least
/// `paste_over` characters (0 never pastes), not into a password field.
pub fn should_paste(text: &str, paste_over: usize, secure: bool) -> bool {
    paste_over > 0 && !secure && text.chars().count() >= paste_over
}

/// Try `open` once, then once after each pause in `backoff`; true when it
/// opened. `sleep` waits that many milliseconds.
pub fn open_with_backoff(open: &mut dyn FnMut() -> bool, backoff: &[u64], sleep: &mut dyn FnMut(u64)) -> bool {
    if open() {
        return true;
    }
    for &ms in backoff {
        sleep(ms);
        if open() {
            return true;
        }
    }
    false
}

/// Why the clipboard could not be saved; the text is typed instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRefused {
    /// Another program held the clipboard through every try.
    Busy,
    /// A format is not plain memory (a bitmap or metafile handle) or its
    /// owner did not render it: it could not be put back.
    Unsaveable(u32),
    /// More than [`MAX_SAVED_BYTES`].
    TooLarge,
    /// Anything else the OS refused.
    Failed(String),
}

/// The OS clipboard. Windows: OpenClipboard (with [`OPEN_BACKOFF_MS`]),
/// EnumClipboardFormats, GlobalAlloc copies. A fake records calls in tests.
pub trait Clipboard {
    /// What `save` keeps; freed when dropped, or handed back by `put_back`.
    type Saved;
    /// Copy every format on the clipboard, at most `max_bytes` in all.
    /// Refused unless every format can be put back as it was.
    fn save(&mut self, max_bytes: usize) -> Result<Self::Saved, SaveRefused>;
    /// Empty the clipboard and put `text` on it, marked to stay out of
    /// clipboard history, cloud sync and clipboard monitors.
    fn put_private_text(&mut self, text: &str) -> Result<(), String>;
    /// Empty the clipboard and put the saved formats back.
    fn put_back(&mut self, saved: Self::Saved) -> Result<(), String>;
    /// Empty the clipboard (the last resort when `put_back` fails).
    fn clear(&mut self) -> Result<(), String>;
}

/// Puts the saved clipboard back when dropped (every error path and a
/// panic), or when [`Restore::finish`] is called. When putting it back
/// fails, the clipboard is emptied: never the agent's text left behind.
pub struct Restore<'a, C: Clipboard> {
    clipboard: &'a mut C,
    saved: Option<C::Saved>,
}

impl<'a, C: Clipboard> Restore<'a, C> {
    pub fn new(clipboard: &'a mut C, saved: C::Saved) -> Self {
        Restore {
            clipboard,
            saved: Some(saved),
        }
    }

    pub fn clipboard(&mut self) -> &mut C {
        self.clipboard
    }

    /// Put it back now; Err says it could not (the clipboard was emptied).
    pub fn finish(mut self) -> Result<(), String> {
        self.restore()
    }

    fn restore(&mut self) -> Result<(), String> {
        let Some(saved) = self.saved.take() else {
            return Ok(());
        };
        // `saved` is moved in and freed inside: nothing is kept past this.
        self.clipboard.put_back(saved).map_err(|e| {
            let cleared = self.clipboard.clear();
            match cleared {
                Ok(()) => format!("clipboard not restored ({e}); it was emptied"),
                Err(c) => format!("clipboard not restored ({e}) and not emptied ({c})"),
            }
        })
    }
}

impl<C: Clipboard> Drop for Restore<'_, C> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

/// How a paste ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// Ctrl+V went out and the clipboard is back as it was.
    Done,
    /// Ctrl+V went out, but the clipboard could not be put back (it was
    /// emptied). The text is in the field: never typed again.
    DoneNotRestored(String),
    /// Nothing was sent and the clipboard is as it was: type the text.
    TypeInstead(String),
}

/// One paste (see the module docs). `ready` re-checks the typing guards
/// right before Ctrl+V; its error aborts (the clipboard is restored and
/// nothing is sent). `ctrl_v` sends Ctrl+V; its error is returned after the
/// clipboard is restored. `wait` is the bounded wait for the app to read.
pub fn paste<C: Clipboard>(
    clipboard: &mut C,
    text: &str,
    ready: &mut dyn FnMut() -> Result<(), String>,
    ctrl_v: &mut dyn FnMut() -> Result<(), String>,
    wait: &mut dyn FnMut(),
) -> Result<Pasted, String> {
    let saved = match clipboard.save(MAX_SAVED_BYTES) {
        Ok(saved) => saved,
        Err(why) => return Ok(Pasted::TypeInstead(format!("clipboard not saved: {why:?}"))),
    };
    let mut guard = Restore::new(clipboard, saved);
    if let Err(e) = guard.clipboard().put_private_text(text) {
        // Restored on drop; nothing was sent, so typing is still safe.
        drop(guard);
        return Ok(Pasted::TypeInstead(format!("clipboard not set: {e}")));
    }
    ready()?;
    ctrl_v()?;
    wait();
    Ok(match guard.finish() {
        Ok(()) => Pasted::Done,
        Err(e) => Pasted::DoneNotRestored(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeClipboard;

    fn user_clipboard() -> FakeClipboard {
        FakeClipboard::holding(vec![(13, b"user's text".to_vec()), (49_161, b"<b>rich</b>".to_vec())])
    }

    fn ok() -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn only_long_plain_text_is_pasted() {
        let long = "x".repeat(40);
        assert!(should_paste(&long, PASTE_OVER_DEFAULT, false));
        assert!(
            !should_paste(&long[..39], PASTE_OVER_DEFAULT, false),
            "under the threshold types"
        );
        // Characters, not bytes: 40 two-byte characters reach it, 39 do not.
        assert!(should_paste(&"é".repeat(40), 40, false));
        assert!(!should_paste(&"é".repeat(39), 40, false));
        assert!(!should_paste(&long, 0, false), "0 turns pasting off");
        assert!(!should_paste(&long, 40, true), "a password field is typed into");
        assert!(should_paste("ab", 1, false));
    }

    #[test]
    fn a_paste_puts_the_text_on_then_restores_the_users_clipboard() {
        let mut clip = user_clipboard();
        let before = clip.formats.clone();
        let (mut sent, mut waited) = (0, 0);
        let out = paste(
            &mut clip,
            "hello world",
            &mut ok,
            &mut || {
                sent += 1;
                Ok(())
            },
            &mut || waited += 1,
        )
        .unwrap();
        assert_eq!(out, Pasted::Done);
        assert_eq!((sent, waited), (1, 1));
        assert_eq!(clip.formats, before, "the user's formats are back");
        assert_eq!(clip.private_puts, vec!["hello world".to_string()]);
        assert!(!clip.holds_agent_text(), "the agent's text is gone");
        assert_eq!(clip.live_saves.get(), 0, "the copy is freed after the restore");
    }

    #[test]
    fn a_clipboard_that_cannot_be_saved_types_instead_and_is_untouched() {
        for refused in [
            SaveRefused::Busy,
            SaveRefused::Unsaveable(2),
            SaveRefused::TooLarge,
            SaveRefused::Failed("x".into()),
        ] {
            let mut clip = user_clipboard();
            clip.refuse_save = Some(refused.clone());
            let before = clip.formats.clone();
            let mut sent = false;
            let out = paste(
                &mut clip,
                "hello",
                &mut ok,
                &mut || {
                    sent = true;
                    Ok(())
                },
                &mut || {},
            )
            .unwrap();
            assert!(matches!(out, Pasted::TypeInstead(_)), "{refused:?}: {out:?}");
            assert!(!sent, "{refused:?}: no Ctrl+V");
            assert_eq!(clip.formats, before);
            assert!(clip.private_puts.is_empty(), "{refused:?}: the text never went on");
        }
    }

    #[test]
    fn the_saved_size_is_capped() {
        let mut clip = FakeClipboard::holding(vec![(8, vec![0; 64])]);
        clip.cap_seen.set(0);
        let _ = paste(&mut clip, "hello", &mut ok, &mut ok, &mut || {});
        assert_eq!(clip.cap_seen.get(), MAX_SAVED_BYTES);
        let mut big = FakeClipboard::holding(vec![(8, vec![0; 64])]);
        assert_eq!(big.save(63).err(), Some(SaveRefused::TooLarge));
        assert!(big.save(64).is_ok());
    }

    #[test]
    fn a_focus_change_before_ctrl_v_aborts_and_restores() {
        let mut clip = user_clipboard();
        let before = clip.formats.clone();
        let mut sent = false;
        let e = paste(
            &mut clip,
            "hello",
            &mut || Err("off_target_window: another window came to the front".into()),
            &mut || {
                sent = true;
                Ok(())
            },
            &mut || {},
        )
        .unwrap_err();
        assert!(e.starts_with("off_target_window"), "{e}");
        assert!(!sent, "no Ctrl+V after a failed check");
        assert_eq!(clip.formats, before, "restored");
        assert!(!clip.holds_agent_text());
        assert_eq!(clip.live_saves.get(), 0);
    }

    #[test]
    fn a_failed_ctrl_v_restores_too() {
        let mut clip = user_clipboard();
        let before = clip.formats.clone();
        let e = paste(
            &mut clip,
            "hello",
            &mut ok,
            &mut || Err("input: SendInput was blocked part way".into()),
            &mut || {},
        )
        .unwrap_err();
        assert!(e.contains("blocked"), "{e}");
        assert_eq!(clip.formats, before);
    }

    #[test]
    fn a_failed_put_restores_and_types() {
        let mut clip = user_clipboard();
        clip.fail_put = true;
        let before = clip.formats.clone();
        let out = paste(&mut clip, "hello", &mut ok, &mut ok, &mut || {}).unwrap();
        assert!(matches!(out, Pasted::TypeInstead(_)), "{out:?}");
        assert_eq!(clip.formats, before);
    }

    #[test]
    fn a_failed_restore_empties_the_clipboard_and_never_types_again() {
        let mut clip = user_clipboard();
        clip.fail_put_back = true;
        let out = paste(&mut clip, "hello", &mut ok, &mut ok, &mut || {}).unwrap();
        assert!(
            matches!(&out, Pasted::DoneNotRestored(e) if e.contains("emptied")),
            "{out:?}"
        );
        assert!(clip.formats.is_empty(), "emptied, not left holding the agent's text");
        assert_eq!(clip.live_saves.get(), 0, "the copy is freed anyway");
    }

    #[test]
    fn a_panic_mid_paste_still_restores() {
        let mut clip = user_clipboard();
        let before = clip.formats.clone();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = paste(&mut clip, "hello", &mut ok, &mut || panic!("boom"), &mut || {});
        }));
        assert!(caught.is_err());
        assert_eq!(clip.formats, before);
    }

    #[test]
    fn an_empty_clipboard_comes_back_empty() {
        let mut clip = FakeClipboard::holding(Vec::new());
        assert_eq!(
            paste(&mut clip, "hello", &mut ok, &mut ok, &mut || {}).unwrap(),
            Pasted::Done
        );
        assert!(clip.formats.is_empty());
    }

    #[test]
    fn opening_a_held_clipboard_backs_off_then_gives_up() {
        let mut tries = 0;
        let mut slept = Vec::new();
        assert!(open_with_backoff(
            &mut || {
                tries += 1;
                tries == 3
            },
            &OPEN_BACKOFF_MS,
            &mut |ms| slept.push(ms)
        ));
        assert_eq!(slept, vec![10, 20]);
        let mut slept = Vec::new();
        assert!(!open_with_backoff(&mut || false, &OPEN_BACKOFF_MS, &mut |ms| slept.push(ms)));
        assert_eq!(slept, OPEN_BACKOFF_MS.to_vec());
        assert!(
            slept.iter().sum::<u64>() <= 400,
            "a busy clipboard costs at most ~0.3 s"
        );
        assert!(RESTORE_BACKOFF_MS.iter().sum::<u64>() > OPEN_BACKOFF_MS.iter().sum::<u64>());
    }
}
