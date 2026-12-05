//! To-dos in the interface (TODO-1..TODO-4): the flow's in Info, with a box
//! to add one; every flow's on their own page, opened by a button at the
//! main pane's top right; how many are open on each flow's row.

use std::collections::HashSet;

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, SharedString, Subscription, Window, div,
    prelude::*, relative,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use leon_core::FlowView;
use leon_core::Intent;
use leon_domain::{FlowId, Todo, TodoId, open_todos, todo_flows};

use crate::drag_line::{self, DragLine, DraggedTodoFlow, Lead};
use crate::icons::{Icon, chevron, icon};
use crate::theme::{self, rem};
use crate::todo_undo::Did;
use crate::widgets::{HEADER_HEIGHT, centered, empty, label, pane_header};
use crate::workspace::{Screen, Workspace, value_of};

/// Room the to-dos button takes at the main pane's top right: the panes'
/// headers keep it free.
pub(crate) const BUTTON_ROOM: f32 = 72.;

/// The key of Info's To do section's fold: the same in every flow, kept
/// across restarts.
const INFO_FOLD: &str = "info:todos";

/// What the to-dos remember between renders.
pub(crate) struct TodoState {
    /// The boxes that add one to the flow shown: when, what.
    pub when: Entity<InputState>,
    pub what: Entity<InputState>,
    /// The flows whose done to-dos are shown, in Info and on the page.
    pub show_done: HashSet<FlowId>,
    /// The to-dos unfolded in Info, their when and whole what shown.
    pub unfolded: HashSet<TodoId>,
    /// The latest tick or removal, while it can be undone.
    pub undo: crate::todo_undo::TodoUndo,
    /// The to-do part being edited, after a double click.
    pub editing: Option<Editing>,
    /// A flow's group being dragged on the To do page, and the place it
    /// would take: the page shows the groups in that order meanwhile.
    pub drag: Option<(FlowId, usize)>,
    /// Where a group shows on the page, all as wide: a dragged one's line
    /// takes that width.
    column: crate::widgets::Area,
}

/// A part of a to-do being edited in place: its box, and where it shows
/// (Info or the To do page).
pub(crate) struct Editing {
    id: TodoId,
    place: String,
    part: Part,
    input: Entity<TextareaState>,
    _subscription: Subscription,
}

/// A part of a to-do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    When,
    What,
}

impl TodoState {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> (Self, Vec<Subscription>) {
        let when = cx.new(|cx| InputState::new(window, cx).placeholder("When…"));
        let what = cx.new(|cx| InputState::new(window, cx).placeholder("What to do"));
        // Enter in either box adds it.
        let subscriptions = [&when, &what]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.add_todo(window, cx);
                    }
                })
            })
            .collect();
        let state = Self {
            when,
            what,
            show_done: HashSet::new(),
            unfolded: HashSet::new(),
            undo: crate::todo_undo::TodoUndo::default(),
            editing: None,
            drag: None,
            column: crate::widgets::Area::default(),
        };
        (state, subscriptions)
    }
}

/// Where the To do page shows a to-do, as a row's `place`.
const PAGE: &str = "page";

impl Workspace {
    /// The boxes' text becomes a to-do of the flow shown: its what is
    /// needed, its when may be left out.
    fn add_todo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Flow(flow) = self.screen else {
            return;
        };
        let (when, what) = (
            value_of(&self.todos.when, cx),
            value_of(&self.todos.what, cx),
        );
        if what.trim().is_empty() {
            return;
        }
        self.core.send(Intent::AddTodo { flow, when, what });
        for input in [&self.todos.when, &self.todos.what] {
            input.update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    /// The flow's to-dos in Info (TODO-2): the open ones, the box to add
    /// one, then the done ones, folded under how many. Its heading folds
    /// all of it, in every flow, until unfolded.
    pub(crate) fn todo_section(&self, flow: FlowId, cx: &mut Context<Self>) -> AnyElement {
        let (done, open) = self.todos_of(flow);
        let folded = self.snapshot.folded_groups.contains(INFO_FOLD);
        // Its heading folds it; folded, how many are open still shows.
        let heading = crate::widgets::fold_toggle(INFO_FOLD.to_owned(), folded)
            .px_3()
            .pt_3()
            .pb_1()
            .child(label("To do").p_0())
            .when(folded && !open.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(rem(10.5))
                        .text_color(theme::fg_faint())
                        .child(open.len().to_string()),
                )
            });
        let section = div().px_1().flex().flex_col().child(heading);
        if folded {
            return section.into_any_element();
        }
        section
            .children(open.into_iter().map(|t| self.info_todo(t, cx)))
            // Like a to-do: its empty box, then the when over the what.
            .child(
                div()
                    .px_3()
                    .pt(rem(8.))
                    .flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .pt(rem(6.))
                            .child(icon(Icon::Pending, theme::fg_faint(), 16.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(rem(6.))
                            .child(Input::new(&self.todos.when).small())
                            .child(Input::new(&self.todos.what).small()),
                    ),
            )
            .children(self.done_todos(flow, &done, "info", cx))
            .into_any_element()
    }

    /// Flow `flow`'s to-dos: the done ones, then the open ones.
    fn todos_of(&self, flow: FlowId) -> (Vec<&Todo>, Vec<&Todo>) {
        self.snapshot
            .todos
            .iter()
            .filter(|t| t.flow == flow)
            .partition(|t| t.done)
    }

    /// A flow's done to-dos, folded under how many; `None` without any.
    fn done_todos(
        &self,
        flow: FlowId,
        done: &[&Todo],
        place: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if done.is_empty() {
            return None;
        }
        let shown = self.todos.show_done.contains(&flow);
        let toggle = div()
            .id(SharedString::from(format!("todos-done-{place}-{}", flow.0)))
            .mx_3()
            .mt_1()
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_size(rem(12.))
            .text_color(theme::fg_muted())
            .hover(|s| s.text_color(theme::fg()))
            .child(chevron(shown, theme::fg_muted(), 14.))
            .child(format!("{} done", done.len()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.todos.show_done.remove(&flow) {
                    this.todos.show_done.insert(flow);
                }
                cx.notify();
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .child(toggle)
                .when(shown, |d| {
                    d.children(done.iter().map(|t| self.todo_row(t, place, cx)))
                })
                .into_any_element(),
        )
    }

    /// One to-do, under a line: its box, which marks it done or open again,
    /// its text, on the To do page how long it has been open ("3d"), and on
    /// hover a red bin that removes it.
    pub(crate) fn todo_row(&self, todo: &Todo, place: &str, cx: &mut Context<Self>) -> AnyElement {
        let (id, done) = (todo.id, todo.done);
        let group = SharedString::from(format!("todo-{place}-{}", id.0));
        let page = place == PAGE;
        div()
            .id(group.clone())
            .group(group.clone())
            // On the page, under a line, set in like the card's head; in Info
            // (a done one), as its open ones.
            .when(page, |d| {
                d.px(rem(14.))
                    .pt(rem(11.))
                    .pb(rem(12.))
                    .border_t_1()
                    .border_color(theme::border())
            })
            .when(!page, |d| d.px_3().py(rem(6.)).rounded_md())
            .flex()
            .items_start()
            .gap_3()
            .hover(|s| s.bg(theme::surface()))
            .child(check(id, done, place, cx))
            // The when over the what; done: struck out.
            .child(div().flex_1().min_w_0().child(if done {
                div()
                    .line_through()
                    .text_color(theme::fg_muted())
                    .child(todo.line())
                    .into_any_element()
            } else {
                self.when_what(todo, place, cx)
            }))
            // Open since: a pill that warms as it waits.
            // On the page only: Info keeps its width for the text.
            .when(!done && page, |d| {
                let color = age_color(crate::left::now_ms() - todo.added_at);
                d.child(div().flex_none().pt(rem(3.)).child(crate::widgets::pill(
                    crate::left::ago(todo.added_at),
                    color,
                    1.,
                )))
            })
            .child(remove(id, group, place, cx))
            .into_any_element()
    }

    /// An open to-do as it reads: what it waits for, muted, an arrow, then
    /// what to do, in markdown with its line breaks kept; what alone when it
    /// waits for nothing. A double click on either part edits it in place.
    fn when_what(&self, todo: &Todo, place: &str, cx: &mut Context<Self>) -> AnyElement {
        let what = self.todo_what(todo, place, cx);
        let what = div().flex_1().min_w_0().text_size(rem(13.5)).child(what);
        if todo.when.trim().is_empty() {
            return what.into_any_element();
        }
        let when = self.todo_part(
            todo,
            place,
            Part::When,
            div()
                .text_size(rem(13.))
                .text_color(theme::fg_muted())
                .child(todo.when.clone())
                .into_any_element(),
            cx,
        );
        // "When" and the when over the what.
        div()
            .flex()
            .flex_col()
            .gap(rem(3.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(rem(6.))
                    // On the when's first line, however many it takes.
                    .child(
                        div()
                            .flex_none()
                            .pt(rem(2.5))
                            .text_size(rem(10.5))
                            .text_color(theme::fg_faint())
                            .child("WHEN"),
                    )
                    .child(div().flex_1().min_w_0().child(when)),
            )
            .child(what)
            .into_any_element()
    }

    /// A to-do's what, in markdown with its line breaks kept, its long
    /// commands in blocks; a double click edits it in place.
    pub(crate) fn todo_what(&self, todo: &Todo, place: &str, cx: &mut Context<Self>) -> AnyElement {
        let shown = crate::markdown::markdown(
            SharedString::from(format!("todo-what-{place}-{}", todo.id.0)),
            &crate::markdown::hard_breaks(&crate::todo_text::long_code_in_blocks(&todo.what)),
        );
        self.todo_part(todo, place, Part::What, shown, cx)
    }

    /// One part of to-do `todo` as `shown`, or its in-place edit box while
    /// it is edited there; a double click starts that edit.
    pub(crate) fn todo_part(
        &self,
        todo: &Todo,
        place: &str,
        part: Part,
        shown: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = todo.id;
        let editing = self
            .todos
            .editing
            .as_ref()
            .filter(|e| e.id == id && e.place == place && e.part == part);
        if let Some(e) = editing {
            return div()
                .w_full()
                .child(crate::widgets::in_place(
                    Textarea::new(&e.input).appearance(false),
                ))
                .into_any_element();
        }
        let todo = todo.clone();
        let place = place.to_owned();
        div()
            .id(SharedString::from(format!(
                "todo-{part:?}-{place}-{}",
                id.0
            )))
            .min_w_0()
            .max_w_full()
            .cursor_text()
            .child(shown)
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        this.edit_todo_part(&todo, &place, part, window, cx);
                    }
                }),
            )
            .into_any_element()
    }

    /// Edits one part of to-do `todo` in place, in a box holding its text:
    /// Enter or leaving the box saves it, Esc gives up (TODO-1).
    pub(crate) fn edit_todo_part(
        &mut self,
        todo: &Todo,
        place: &str,
        part: Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = match part {
            Part::When => todo.when.clone(),
            Part::What => todo.what.clone(),
        };
        let input = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true);
            state.set_value(text, window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(
                event,
                InputEvent::PressEnter { shift: false, .. } | InputEvent::Blur
            ) {
                this.save_todo_edit(cx);
            }
        });
        gpui::Focusable::focus_handle(&input, cx).focus(window, cx);
        self.todos.editing = Some(Editing {
            id: todo.id,
            place: place.to_owned(),
            part,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Saves the part being edited, the other part as it was.
    fn save_todo_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.todos.editing.take() else {
            return;
        };
        let text = crate::workspace::text_of(&editing.input, cx);
        if let Some(todo) = self.snapshot.todos.iter().find(|t| t.id == editing.id) {
            let (when, what) = match editing.part {
                Part::When => (text, todo.what.clone()),
                Part::What => (todo.when.clone(), text),
            };
            self.core.send(Intent::EditTodo {
                id: editing.id,
                when,
                what,
            });
        }
        cx.notify();
    }

    /// The buttons at the main pane's top right: the to-dos', with how many
    /// are open in every flow, opening their page or, on it, closing it
    /// (TODO-3); then, on a
    /// flow while the right pane is closed, the one opening it again.
    pub(crate) fn todos_corner(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = open_todos(&self.snapshot.todos, None);
        let here = self.screen == Screen::Todos;
        let reopen = matches!(self.screen, Screen::Flow(_)) && !self.panes.right_open;
        div()
            .absolute()
            .top(rem((HEADER_HEIGHT - 28.) / 2.))
            .right(rem(12.))
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .id("todos-button")
                    .flex()
                    .items_center()
                    .gap(rem(5.))
                    .px_2()
                    .py(rem(4.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(rem(12.5))
                    .text_color(theme::fg_muted())
                    .hover(|s| s.bg(theme::surface_2()).text_color(theme::fg()))
                    .when(here, |d| d.bg(theme::accent_soft()).text_color(theme::fg()))
                    .child(icon(Icon::Todo, theme::fg_muted(), 15.))
                    .when(count > 0, |d| d.child(count.to_string()))
                    // Clicked again on the page, it goes back to the place before.
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_todos(window, cx))),
            )
            .when(reopen, |d| {
                d.child(
                    div()
                        .id("right-open")
                        .p(rem(4.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::surface_2()))
                        .child(icon(Icon::Panel, theme::fg_muted(), 16.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.panes.right_open = true;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    /// Every flow's to-dos, in the main pane (TODO-3): a group per flow with
    /// open ones, in the order the user dragged them to, the flow's name
    /// opening it, its done ones folded; a drag let go elsewhere changes
    /// nothing.
    pub(crate) fn render_todos(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !cx.has_active_drag() {
            self.todos.drag = None;
        }
        let count = open_todos(&self.snapshot.todos, None);
        let order = todo_flows(
            self.snapshot.flows.iter().map(|f| &f.flow),
            &self.snapshot.todos,
        );
        let before: std::rc::Rc<[FlowId]> = order.clone().into();
        let groups: Vec<AnyElement> = drag_line::shown(&order, self.todos.drag)
            .into_iter()
            .filter_map(|id| self.snapshot.flow(id))
            .map(|view| self.todo_group(view, std::rc::Rc::clone(&before), cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(pane_header("To do", Some(format!("{count} open"))))
            .child(
                div()
                    .id("todos-page")
                    .flex_1()
                    .overflow_y_scroll()
                    .on_drop(drag_line::dropped::<DraggedTodoFlow, _>(
                        order,
                        |this| &mut this.todos.drag,
                        Intent::OrderTodoFlows,
                        cx,
                    ))
                    .child(centered(
                        880.,
                        div()
                            .px_6()
                            .py_5()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .when(groups.is_empty(), |d| {
                                d.child(empty("Nothing to do: every to-do is done."))
                            })
                            .children(groups),
                    )),
            )
            .into_any_element()
    }

    /// One flow's to-dos on the page (`order`: the page's before a drag):
    /// its title and project, "Open flow" on the right, its open ones; its
    /// done ones show in its Info. Dragged by its header among the others, its line, as wide as
    /// the group, follows the mouse, its place left empty, like a project's
    /// in the left pane.
    fn todo_group(
        &self,
        view: &FlowView,
        order: std::rc::Rc<[FlowId]>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let flow = view.flow.id;
        let dragged = self.todos.drag.is_some_and(|(id, _)| id == flow);
        let (done, open) = self.todos_of(flow);
        let project = self
            .snapshot
            .projects
            .iter()
            .find(|p| p.id == view.flow.project)
            .map(|p| p.name.clone());
        // Its pull requests' colour, as on its row in the left pane; faint
        // without any.
        let prs: Vec<leon_domain::PullRequest> =
            self.snapshot.prs_of(view).into_iter().cloned().collect();
        let color = crate::flow_prs::prs_color(&prs).unwrap_or_else(theme::fg_faint);
        // Its title and project; on the right, how many are done and "Open
        // flow", the one way to open it from here.
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(rem(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(view.flow.title.clone()),
                    )
                    .children(project.map(|name| {
                        div()
                            .text_size(rem(12.))
                            .text_color(theme::fg_muted())
                            .child(name)
                    })),
            )
            .child(div().flex_1())
            .child(progress(done.len(), done.len() + open.len()))
            .child(
                div()
                    .flex_none()
                    .text_size(rem(12.))
                    .child(crate::gh_rows::flow_link(
                        &format!("todos-{}", flow.0),
                        flow,
                        cx,
                    )),
            )
            .into_any_element();
        let count = open.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        if !dragged {
            rows.extend(open.into_iter().map(|t| self.todo_row(t, PAGE, cx)));
        }
        let name = SharedString::from(view.flow.title.clone());
        let column = self.todos.column.clone();
        let group = self.group_with(
            format!("todos:{}", flow.0),
            color,
            title,
            None,
            rows,
            move |header| {
                header
                    // The card's head, as wide as it.
                    .px(rem(14.))
                    .py(rem(11.))
                    // The card's top corners, its border aside.
                    .rounded_none()
                    .rounded_t(rem(11.))
                    .when(dragged, |d| d.opacity(0.))
                    .on_drag(DraggedTodoFlow(flow), move |_, grip, window, cx| {
                        let what = (Lead::Mark(color), name.clone(), count);
                        // The group's whole width, as it shows.
                        let width = column.get().map_or(grip.x, |b| b.size.width);
                        cx.new(|cx| DragLine::new(what, width, grip.x, window, cx))
                    })
            },
        );
        div()
            .relative()
            .on_drag_move(drag_line::over(
                flow,
                order,
                |d: &DraggedTodoFlow| d.0,
                |this| &mut this.todos.drag,
                cx,
            ))
            // A card per flow, as Doctor's.
            .child(crate::doctor::card().child(group))
            .child(crate::widgets::probe(self.todos.column.clone()))
            .into_any_element()
    }
}

/// How many of a flow's to-dos are done: a short bar, then "1/3 done".
fn progress(done: usize, total: usize) -> AnyElement {
    #[allow(clippy::cast_precision_loss)]
    let share = if total == 0 {
        0.
    } else {
        done as f32 / total as f32
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(rem(7.))
        .text_size(rem(12.))
        .text_color(theme::fg_muted())
        .child(
            div()
                .w(rem(36.))
                .h(rem(3.))
                .rounded_full()
                .bg(theme::surface_2())
                .child(
                    div()
                        .h_full()
                        .w(relative(share))
                        .rounded_full()
                        .bg(theme::fg_muted()),
                ),
        )
        .child(format!("{done}/{total} done"))
        .into_any_element()
}

/// The colour of a to-do open for `age_ms`: muted its first two days,
/// amber from two days, red from a week.
fn age_color(age_ms: i64) -> gpui::Rgba {
    const DAY: i64 = 24 * 60 * 60 * 1000;
    match age_ms {
        a if a >= 7 * DAY => theme::err(),
        a if a >= 2 * DAY => theme::warn(),
        _ => theme::fg_muted(),
    }
}

/// A to-do's box: a click ticks an open one (done at once, with a note to
/// undo it), or opens a done one again.
pub(crate) fn check(
    id: TodoId,
    done: bool,
    place: &str,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let (glyph, color) = if done {
        (Icon::Passed, theme::ok())
    } else {
        (Icon::Pending, theme::fg_muted())
    };
    div()
        .id(SharedString::from(format!("todo-check-{place}-{}", id.0)))
        .flex_none()
        .pt(rem(2.))
        .cursor_pointer()
        .hover(|s| s.opacity(0.7))
        .child(icon(glyph, color, 16.))
        .on_click(cx.listener(move |this, _, _, cx| {
            if done {
                this.core.send(Intent::SetTodoDone(id, false));
            } else {
                this.do_todo(id, Did::Done, cx);
            }
        }))
        .into_any_element()
}

/// A to-do's small red bin, shown on hover: a click removes it at once,
/// with a note to undo it.
pub(crate) fn remove(
    id: TodoId,
    group: SharedString,
    place: &str,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    div()
        .id(SharedString::from(format!("todo-remove-{place}-{}", id.0)))
        .flex_none()
        .rounded(rem(4.))
        .cursor_pointer()
        .p(rem(3.))
        .opacity(0.)
        .group_hover(group, |s| s.opacity(1.))
        .hover(|s| s.bg(theme::surface_2()))
        .child(icon(Icon::Trash, theme::err(), 13.))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.do_todo(id, Did::Removed, cx);
        }))
        .into_any_element()
}

/// How many to-dos of flow `flow` are open, for its row in the left pane
/// (TODO-4); `None` when none are.
pub(crate) fn todo_count(todos: &[Todo], flow: FlowId) -> Option<AnyElement> {
    let count = open_todos(todos, Some(flow));
    (count > 0).then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(rem(3.))
            .text_color(theme::fg_muted())
            .child(icon(Icon::Todo, theme::fg_muted(), 13.))
            .child(count.to_string())
            .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    use super::age_color;
    use crate::theme;

    /// A to-do warms as it waits: grey its first two days, amber, then red
    /// from a week.
    #[test]
    fn a_to_do_s_age_has_a_colour() {
        const HOUR: i64 = 60 * 60 * 1000;
        let cases = [
            (0, theme::fg_muted()),
            (47 * HOUR, theme::fg_muted()),
            (48 * HOUR, theme::warn()),
            (6 * 24 * HOUR, theme::warn()),
            (7 * 24 * HOUR, theme::err()),
        ];
        for (age, color) in cases {
            assert_eq!(age_color(age), color, "{age}");
        }
    }
}

#[cfg(all(test, feature = "preview"))]
mod preview_tests {
    use std::sync::Arc;

    use crate::test_data::todo;
    use gpui::TestAppContext;
    use leon_core::Intent;
    use leon_domain::{FlowId, TodoId};

    use super::Part;
    use crate::message_input::write_in;
    use crate::workspace::{Screen, value_of};
    use crate::workspace_tests::{one_flow, workspace};

    #[gpui::test]
    fn adding_a_todo_requires_what_and_clears_both_inputs(cx: &mut TestAppContext) {
        let (view, mut core, cx) = workspace(cx, one_flow());
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.screen = Screen::Flow(FlowId(1));
                w.todos.when.update(cx, |state, cx| {
                    state.set_value("the deploy finishes", window, cx);
                });
                w.todos.what.update(cx, |state, cx| {
                    state.set_value("run the smoke test", window, cx);
                });
                w.add_todo(window, cx);
                assert_eq!(
                    core.intents.try_recv().unwrap(),
                    Intent::AddTodo {
                        flow: FlowId(1),
                        when: "the deploy finishes".into(),
                        what: "run the smoke test".into(),
                    }
                );
                assert_eq!(value_of(&w.todos.when, cx), "");
                assert_eq!(value_of(&w.todos.what, cx), "");

                w.todos.when.update(cx, |state, cx| {
                    state.set_value("later", window, cx);
                });
                w.add_todo(window, cx);
                assert!(core.intents.try_recv().is_err());
                assert_eq!(value_of(&w.todos.when, cx), "later");
            });
        });
    }

    #[gpui::test]
    fn editing_a_todo_part_preserves_the_other_part(cx: &mut TestAppContext) {
        let mut snapshot = one_flow();
        Arc::make_mut(&mut snapshot.todos).push(todo(7));
        let (view, mut core, cx) = workspace(cx, snapshot);
        let todo = todo(7);
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.edit_todo_part(&todo, "info", Part::What, window, cx);
                let input = &w.todos.editing.as_ref().unwrap().input;
                write_in(input, "publish the changelog".into(), window, cx);
                w.save_todo_edit(cx);
                assert_eq!(
                    core.intents.try_recv().unwrap(),
                    Intent::EditTodo {
                        id: TodoId(7),
                        when: "the build is green".into(),
                        what: "publish the changelog".into(),
                    }
                );
                assert!(w.todos.editing.is_none());
            });
        });
    }
}
