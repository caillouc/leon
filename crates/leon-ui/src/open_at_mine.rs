//! Where an answer not read yet is read from (CONV-15): its conversation
//! opens at the user's last message, once, whether its tab was just opened
//! or was already on screen when the answer came (Leon behind another app).

use leon_domain::ConversationId;

/// The conversation shown while its answer was unread, and the one whose
/// transcript opens at the user's last message when next drawn.
#[derive(Debug, Default)]
pub(crate) struct OpenAtMine {
    shown_unread: Option<ConversationId>,
    pending: Option<ConversationId>,
}

impl OpenAtMine {
    /// Conversation `shown` is on screen (none: no agent's tab), its answer
    /// `unread` or not: newly shown unread, or newly unread while shown, it
    /// is to open at the user's last message.
    pub(crate) fn shown(&mut self, shown: Option<ConversationId>, unread: bool) {
        // Left before its transcript was drawn: not when back on it, read.
        if self.pending != shown {
            self.pending = None;
        }
        let unread = shown.filter(|_| unread);
        if unread.is_some() && unread != self.shown_unread {
            self.pending = unread;
        }
        self.shown_unread = unread;
    }

    /// Whether `conversation`'s transcript, drawn now, is to open at the
    /// user's last message; once.
    pub(crate) fn take(&mut self, conversation: ConversationId) -> bool {
        let open = self.pending == Some(conversation);
        if open {
            self.pending = None;
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use leon_domain::ConversationId;

    use super::OpenAtMine;

    /// Each frame: the conversation shown, whether its answer is unread,
    /// and whether its transcript, drawn, opens at the user's last message.
    #[test]
    fn an_unread_answer_opens_at_the_users_last_message_once() {
        type Frame = (Option<ConversationId>, bool, bool);
        let (a, b) = (Some(ConversationId(1)), Some(ConversationId(2)));
        let cases: [(&str, Vec<Frame>); 6] = [
            (
                "opened unread, then read",
                vec![(a, true, true), (a, false, false), (a, false, false)],
            ),
            ("opened read", vec![(None, false, false), (a, false, false)]),
            (
                "on screen while Leon is behind: the answer comes unread",
                vec![(a, false, false), (a, true, true), (a, true, false)],
            ),
            (
                "from one unread answer to another",
                vec![(a, true, true), (b, true, true)],
            ),
            (
                "the Flow tab between two visits of an unread answer",
                vec![(a, true, true), (None, false, false), (a, true, true)],
            ),
            (
                "marked unread on screen",
                vec![(a, false, false), (a, true, true), (a, false, false)],
            ),
        ];
        for (case, frames) in cases {
            let mut open = OpenAtMine::default();
            for (n, (shown, unread, opens)) in frames.into_iter().enumerate() {
                open.shown(shown, unread);
                let drawn = shown.is_some_and(|c| open.take(c));
                assert_eq!(drawn, opens, "{case}, frame {n}");
            }
        }
    }

    /// Opened unread, its transcript not loaded yet: it opens at the user's
    /// last message once loaded, even though it is read by then.
    #[test]
    fn a_transcript_loaded_late_still_opens_there() {
        let a = Some(ConversationId(1));
        let mut open = OpenAtMine::default();
        open.shown(a, true);
        open.shown(a, false);
        assert!(open.take(ConversationId(1)));
        assert!(!open.take(ConversationId(1)));
    }
}
