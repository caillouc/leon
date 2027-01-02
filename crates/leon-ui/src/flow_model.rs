//! What the flow diagram shows (FLOW-4, FLOW-5), built from what the agent
//! conversations actually did: boxes, arrows with their messages, and where each
//! box sits. No rendering here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use leon_core::{ConversationView, TranscriptView};
use leon_domain::{ConversationId, Entry, Status};

/// A box: the user, or an conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Node {
    You,
    Conversation(ConversationId),
}

/// What an arrow carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EdgeKind {
    /// Messages asking for work: yours, or requests between agents.
    Prompt,
    /// Answers.
    Report,
    /// A question waiting for you.
    Question,
    /// A conversation carries on the other's work, as the agent that
    /// started it said: no message, no label.
    HandOff,
}

/// One message on an arrow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub at: i64,
    pub label: &'static str,
    pub text: String,
}

/// An arrow: every message of one kind from one box to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edge {
    pub from: Node,
    pub to: Node,
    pub kind: EdgeKind,
    pub items: Vec<Item>,
}

/// How many messages a line of arrows carries: what its label shows, its
/// kind told by its colour (the legend says which).
pub(crate) fn count(edges: &[&Edge]) -> usize {
    edges.iter().map(|e| e.items.len()).sum()
}

/// What a line of arrows of one kind between two boxes carries, one way or
/// both, in words: "prompt", "2 reports".
pub(crate) fn label(edges: &[&Edge]) -> String {
    let Some(first) = edges.first() else {
        return String::new();
    };
    let n = count(edges);
    let (one, many) = match (first.kind, first.from, first.to) {
        (EdgeKind::Question, _, _) => ("question", "questions"),
        (EdgeKind::HandOff, _, _) => return "hands off to".to_owned(),
        (EdgeKind::Prompt, Node::You, _) => ("your message", "messages"),
        (EdgeKind::Prompt, _, _) => ("prompt", "prompts"),
        (EdgeKind::Report, _, Node::You) => ("answer", "answers"),
        (EdgeKind::Report, _, _) => ("report", "reports"),
    };
    if n > 1 {
        format!("{n} {many}")
    } else {
        one.to_owned()
    }
}

/// How see-through the arrows between a box and the one that started it
/// are, when it carries on a third one's work (FLOW-4).
pub(crate) const FAINT: f32 = 0.22;
/// How see-through what a hovered box does not light up is.
pub(crate) const DIM: f32 = 0.13;

/// Boxes, arrows, who started each conversation and whose work it carries on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FlowModel {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// The box that started each conversation's box: "You" or another conversation.
    pub parent: HashMap<Node, Node>,
    /// The box whose work a conversation's box carries on, when that is
    /// another box of the flow than its parent.
    pub continues: HashMap<Node, Node>,
    /// Each conversation's agent (its CLI's name without one): the layout keeps
    /// an agent's conversations together.
    pub agent: HashMap<Node, String>,
}

impl FlowModel {
    /// The user sent this box's conversation a message: its box says so.
    pub(crate) fn talked_to(&self, node: Node) -> bool {
        self.edges
            .iter()
            .any(|e| e.from == Node::You && e.to == node && e.kind == EdgeKind::Prompt)
    }

    /// What hovering `node` lights up: it, the boxes of its chain of
    /// hand-offs, and the boxes it has arrows with. Nothing for a box in no
    /// chain, "You" included: the diagram stays as it is.
    pub(crate) fn lit(&self, node: Node) -> Option<HashSet<Node>> {
        if !self
            .continues
            .iter()
            .any(|(me, other)| *me == node || *other == node)
        {
            return None;
        }
        let mut lit = HashSet::from([node]);
        let mut todo = vec![node];
        while let Some(here) = todo.pop() {
            for (me, other) in &self.continues {
                let next = match (*me == here, *other == here) {
                    (true, _) => *other,
                    (_, true) => *me,
                    _ => continue,
                };
                if lit.insert(next) {
                    todo.push(next);
                }
            }
        }
        for e in &self.edges {
            if e.from == node || e.to == node {
                lit.extend([e.from, e.to]);
            }
        }
        Some(lit)
    }

    /// One of `a` and `b` started the other, which carries on a third
    /// box's work: they do not pull each other, their arrows are faint.
    pub(crate) fn loose(&self, a: Node, b: Node) -> bool {
        [(a, b), (b, a)].into_iter().any(|(starter, other)| {
            self.continues.contains_key(&other) && self.parent.get(&other) == Some(&starter)
        })
    }
}

/// Builds the flow of one flow from its conversations (in order) and
/// their loaded transcripts.
pub(crate) fn build(
    conversations: &[&ConversationView],
    transcripts: &HashMap<ConversationId, Arc<TranscriptView>>,
) -> FlowModel {
    let mut nodes = vec![Node::You];
    let mut parent = HashMap::new();
    let mut agent = HashMap::new();
    for s in conversations {
        let me = Node::Conversation(s.conversation.id);
        parent.insert(
            me,
            s.conversation
                .started_by
                .map_or(Node::You, Node::Conversation),
        );
        let settings = &s.conversation.settings;
        agent.insert(
            me,
            settings
                .agent
                .clone()
                .unwrap_or_else(|| settings.backend.display_name().to_owned()),
        );
        nodes.push(me);
    }
    let continues: HashMap<Node, Node> = conversations
        .iter()
        .filter_map(|s| {
            let me = Node::Conversation(s.conversation.id);
            let other = Node::Conversation(s.conversation.continues?);
            (nodes.contains(&other) && parent.get(&me) != Some(&other)).then_some((me, other))
        })
        .collect();
    let mut edges: Vec<Edge> = Vec::new();
    let mut add = |from: Node, to: Node, kind: EdgeKind, item: Item| match edges
        .iter_mut()
        .find(|e| e.from == from && e.to == to && e.kind == kind)
    {
        Some(edge) => edge.items.push(item),
        None => edges.push(Edge {
            from,
            to,
            kind,
            items: vec![item],
        }),
    };
    for s in conversations {
        let me = Node::Conversation(s.conversation.id);
        let entries = transcripts
            .get(&s.conversation.id)
            .map_or_default(|t| t.entries.as_slice());
        // Who its answers go to: the user (`None`) or the agent whose
        // request it works on, as Leon routes them.
        let mut to: Option<ConversationId> = None;
        let mut answer: Option<(i64, &str)> = None;
        for e in entries {
            to = leon_domain::answers_to(to, &e.entry, |from| {
                conversations.iter().any(|c| {
                    c.conversation.id == from
                        && c.conversation.started_by == Some(s.conversation.id)
                })
            });
            match &e.entry {
                Entry::User { text } => {
                    answer = None;
                    add(
                        Node::You,
                        me,
                        EdgeKind::Prompt,
                        item(e.at, "Your message", text),
                    );
                }
                Entry::FromAgent {
                    from,
                    text,
                    answer: is_answer,
                } => {
                    answer = None;
                    let (kind, label) = if *is_answer {
                        (EdgeKind::Report, "Answer")
                    } else {
                        (EdgeKind::Prompt, "Request")
                    };
                    add(Node::Conversation(*from), me, kind, item(e.at, label, text));
                }
                // Started for you by an agent: its answers go to you.
                Entry::ForYou { from, text } => {
                    answer = None;
                    add(
                        Node::Conversation(*from),
                        me,
                        EdgeKind::Prompt,
                        item(e.at, "Request for you", text),
                    );
                }
                Entry::Agent { text } => answer = Some((e.at, text)),
                Entry::TurnEnd { .. } => {
                    if let Some((at, text)) = answer.take().filter(|_| to.is_none()) {
                        add(
                            me,
                            Node::You,
                            EdgeKind::Report,
                            item(at, "Answer to you", text),
                        );
                    }
                }
                Entry::Tool { .. } | Entry::Notice { .. } | Entry::Error { .. } => {}
            }
        }
        // The native card comes first, then the unanswered sheet titles in order.
        let at = entries.last().map_or(0, |e| e.at);
        for title in s
            .question
            .iter()
            .map(|q| &q.title)
            .chain(s.asked.iter().map(|q| &q.title))
        {
            add(
                me,
                Node::You,
                EdgeKind::Question,
                item(at, "Question to you", title),
            );
        }
    }
    // In the boxes' order, the same way each time.
    edges.extend(nodes.iter().filter_map(|me| {
        continues.get(me).map(|other| Edge {
            from: *other,
            to: *me,
            kind: EdgeKind::HandOff,
            items: Vec::new(),
        })
    }));
    FlowModel {
        nodes,
        edges,
        parent,
        continues,
        agent,
    }
}

fn item(at: i64, label: &'static str, text: &str) -> Item {
    Item {
        at,
        label,
        text: text.to_owned(),
    }
}

/// Status line of a box.
pub(crate) fn status_text(s: &ConversationView, waiting_for: &[String]) -> String {
    match s.shown_status() {
        Status::Running if s.subagents.running > 0 => {
            let n = s.subagents.running;
            format!(
                "Working · {n} subagent{} running",
                if n == 1 { "" } else { "s" }
            )
        }
        Status::Running => "Working".to_owned(),
        Status::NeedsInput => {
            crate::answer_sheet::questions_for_you([s]).unwrap_or_else(|| "Needs you".to_owned())
        }
        Status::Error => "Stopped with an error".to_owned(),
        Status::Idle if waiting_for.is_empty() => "Done".to_owned(),
        Status::Idle => format!("Waiting for {}", waiting_for.join(", ")),
    }
}

/// Pan and zoom: screen = world × scale + offset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub scale: f32,
    pub tx: f32,
    pub ty: f32,
}

pub(crate) const MIN_ZOOM: f32 = 0.25;
pub(crate) const MAX_ZOOM: f32 = 2.5;

impl View {
    /// Everything visible in a `width` × `height` area, centred, not bigger
    /// than 110 %.
    pub(crate) fn fit(world: Rect, width: f32, height: f32) -> Self {
        // Room above for the totals bar and the "+ New conversation" button,
        // below for the legend and the zoom.
        let (pad_x, top, bottom) = (36., 110., 76.);
        let scale = ((width - pad_x * 2.) / world.w)
            .min((height - top - bottom) / world.h)
            .clamp(MIN_ZOOM, 1.1);
        Self {
            scale,
            tx: (width - world.w * scale) / 2. - world.x * scale,
            ty: top + (height - top - bottom - world.h * scale) / 2. - world.y * scale,
        }
    }

    /// Zooms by `factor` keeping the point under (`mx`, `my`) still.
    pub(crate) fn zoom_at(self, mx: f32, my: f32, factor: f32) -> Self {
        let scale = (self.scale * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let f = scale / self.scale;
        Self {
            scale,
            tx: mx - (mx - self.tx) * f,
            ty: my - (my - self.ty) * f,
        }
    }

    pub(crate) fn to_screen(self, p: Pt) -> Pt {
        Pt {
            x: p.x * self.scale + self.tx,
            y: p.y * self.scale + self.ty,
        }
    }
}

pub(crate) mod arrows;
pub(crate) mod force;
pub(crate) mod layout;
mod start;
#[cfg(test)]
mod tests;

pub(crate) use arrows::{Line, draw};
pub(crate) use force::Sim;
pub(crate) use layout::{Pt, Rect, Step, bends, bounds, rect};
