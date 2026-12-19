//! The running app: model, update, view and input, without a window.
//!
//! ```text
//!   input event ──> Program::handle ──> hit test ──> Msg
//!                                                     │
//!   paint <── layout <── view(&Model) <── update(&mut Model, Msg)
//! ```
//!
//! [`Program`] owns the model and the current element tree. The platform
//! backend (omnigear-win) only translates OS events into [`InputEvent`]s,
//! asks the program to paint, and shows the cursor it asks for. Everything
//! else, including hover, press, keyboard focus and scrolling, lives here
//! and is unit tested without a window.
//!
//! Work that must not block the UI (network, devices) runs on another
//! thread and reports back through a [`Proxy`].

use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use crate::canvas::{Canvas, Fill, Stroke, TextMeasure};
use crate::element::{Element, Interaction, WidgetId};
use crate::geometry::{Point, Rect, Size};
use crate::theme::Theme;

/// How far one notch of the mouse wheel scrolls, in DIPs.
const WHEEL_STEP: f32 = 48.0;

/// Something the user did, in DIPs relative to the window's client area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    /// The mouse moved to a point.
    PointerMoved(Point),
    /// The mouse left the window.
    PointerLeft,
    /// The main mouse button went down at a point.
    PointerPressed(Point),
    /// The main mouse button went up at a point.
    PointerReleased(Point),
    /// The mouse wheel turned by `notches` (positive scrolls up).
    Wheel {
        /// Wheel notches; fractions come from smooth-scrolling devices.
        notches: f32,
    },
    /// A key was pressed.
    Key(Key),
}

/// The keys the UI reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Tab: focus the next clickable element.
    Tab,
    /// Shift+Tab: focus the previous clickable element.
    BackTab,
    /// Enter or Space: click the focused element.
    Activate,
    /// Escape: remove the keyboard focus.
    Escape,
}

/// The mouse cursor the window should show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// The normal arrow.
    Arrow,
    /// A hand, over clickable elements.
    Hand,
}

/// Sends messages to a running [`Program`] from any thread.
///
/// The backend creates it; `wake` makes the UI thread look for new
/// messages.
pub struct Proxy<Msg> {
    sender: Sender<Msg>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl<Msg> Proxy<Msg> {
    /// Creates a proxy that queues messages in `sender` and calls `wake`
    /// after each one.
    pub fn new(sender: Sender<Msg>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            sender,
            wake: Arc::new(wake),
        }
    }

    /// Sends `msg` to the program.
    ///
    /// Returns `false` if the program has ended; the message is dropped
    /// then, as nobody is left to show it.
    pub fn send(&self, msg: Msg) -> bool {
        let sent = self.sender.send(msg).is_ok();
        if sent {
            (self.wake)();
        }
        sent
    }
}

impl<Msg> Clone for Proxy<Msg> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            wake: Arc::clone(&self.wake),
        }
    }
}

impl<Msg> fmt::Debug for Proxy<Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Proxy").finish_non_exhaustive()
    }
}

/// The function that changes the model for a message.
pub type Update<Model, Msg> = Box<dyn FnMut(&mut Model, Msg)>;

/// The function that describes the screen for a model.
pub type View<Model, Msg> = Box<dyn Fn(&Model) -> Element<Msg>>;

/// A model with its update and view functions and the current UI state.
pub struct Program<Model, Msg> {
    model: Model,
    update: Update<Model, Msg>,
    view: View<Model, Msg>,
    theme: Theme,
    root: Element<Msg>,
    viewport: Size,
    content_height: f32,
    scroll: f32,
    pointer: Option<Point>,
    interaction: Interaction,
    focused: Option<WidgetId>,
}

impl<Model, Msg: Clone> Program<Model, Msg> {
    /// Creates a program showing `view(&model)`.
    ///
    /// Nothing is laid out until the first [`Program::resize`].
    pub fn new(
        model: Model,
        update: impl FnMut(&mut Model, Msg) + 'static,
        view: impl Fn(&Model) -> Element<Msg> + 'static,
        theme: Theme,
    ) -> Self {
        let root = view(&model);
        Self {
            model,
            update: Box::new(update),
            view: Box::new(view),
            theme,
            root,
            viewport: Size::ZERO,
            content_height: 0.0,
            scroll: 0.0,
            pointer: None,
            interaction: Interaction::default(),
            focused: None,
        }
    }

    /// Returns the model.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Returns the theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Returns the current element tree.
    pub fn root(&self) -> &Element<Msg> {
        &self.root
    }

    /// Returns how far the content is scrolled up, in DIPs.
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Returns the cursor for the current mouse position.
    pub fn cursor(&self) -> Cursor {
        if self.interaction.hovered.is_some() {
            Cursor::Hand
        } else {
            Cursor::Arrow
        }
    }

    /// Sets the size of the window's client area and lays the tree out
    /// again.
    pub fn resize(&mut self, viewport: Size, text: &mut dyn TextMeasure) {
        self.viewport = viewport;
        self.relayout(text);
    }

    /// Reacts to one input event.
    ///
    /// Returns whether the window must be painted again.
    pub fn handle(&mut self, event: InputEvent, text: &mut dyn TextMeasure) -> bool {
        match event {
            InputEvent::PointerMoved(point) => {
                self.pointer = Some(point);
                self.update_hover()
            }
            InputEvent::PointerLeft => {
                self.pointer = None;
                self.update_hover()
            }
            InputEvent::PointerPressed(point) => {
                self.pointer = Some(point);
                self.focused = None;
                self.interaction.pressed = self.root.hit_test(point);
                self.update_hover();
                true
            }
            InputEvent::PointerReleased(point) => {
                self.pointer = Some(point);
                let pressed = self.interaction.pressed.take();
                if let Some(id) = pressed
                    && self.root.hit_test(point) == Some(id)
                {
                    self.click(id, text);
                }
                self.update_hover();
                true
            }
            InputEvent::Wheel { notches } => {
                let before = self.scroll;
                self.scroll_to(self.scroll - notches * WHEEL_STEP, text);
                (self.scroll - before).abs() > f32::EPSILON
            }
            InputEvent::Key(key) => self.handle_key(key, text),
        }
    }

    /// Updates the model with `msg` and rebuilds the tree.
    pub fn dispatch(&mut self, msg: Msg, text: &mut dyn TextMeasure) {
        (self.update)(&mut self.model, msg);
        self.root = (self.view)(&self.model);
        self.relayout(text);
    }

    /// Paints the whole window: background, tree and focus ring.
    pub fn paint(&self, canvas: &mut dyn Canvas) {
        let viewport = Rect::from_origin_size(Point::default(), self.viewport);
        paint_root(&self.root, viewport, canvas, &self.theme, &self.interaction);
        if let Some(element) = self.focused.and_then(|id| self.root.find(id)) {
            let metrics = &self.theme.metrics;
            let gap = metrics.focus_width;
            canvas.stroke_rect(
                element.rect().inset(-gap, -gap),
                self.theme.radii.medium,
                Stroke::solid(self.theme.colors.focus, metrics.focus_width),
            );
        }
    }

    fn click(&mut self, id: WidgetId, text: &mut dyn TextMeasure) {
        if let Some(msg) = self.root.message(id).cloned() {
            self.dispatch(msg, text);
        }
    }

    fn handle_key(&mut self, key: Key, text: &mut dyn TextMeasure) -> bool {
        match key {
            Key::Tab | Key::BackTab => {
                let ids = self.root.clickable_ids();
                self.focused = next_focus(&ids, self.focused, key == Key::BackTab);
                self.reveal_focus(text);
                true
            }
            Key::Activate => {
                if let Some(id) = self.focused {
                    self.click(id, text);
                }
                self.focused.is_some()
            }
            Key::Escape => self.focused.take().is_some(),
        }
    }

    /// Scrolls so that the focused element is fully visible.
    fn reveal_focus(&mut self, text: &mut dyn TextMeasure) {
        let Some(rect) = self
            .focused
            .and_then(|id| self.root.find(id))
            .map(Element::rect)
        else {
            return;
        };
        let margin = self.theme.spacing.l;
        if rect.y < margin {
            self.scroll_to(self.scroll + rect.y - margin, text);
        } else if rect.bottom() > self.viewport.height - margin {
            self.scroll_to(
                self.scroll + rect.bottom() - self.viewport.height + margin,
                text,
            );
        }
    }

    fn scroll_to(&mut self, scroll: f32, text: &mut dyn TextMeasure) {
        let max = (self.content_height - self.viewport.height).max(0.0);
        self.scroll = scroll.clamp(0.0, max);
        self.relayout(text);
    }

    /// Lays the tree out for the viewport and scroll position, keeping the
    /// focus and hover on the same elements.
    fn relayout(&mut self, text: &mut dyn TextMeasure) {
        let available = Size::new(self.viewport.width, f32::INFINITY);
        self.content_height = self.root.measure(available, text, &self.theme).height;
        let max = (self.content_height - self.viewport.height).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max);
        let height = self.content_height.max(self.viewport.height);
        let rect = Rect::new(0.0, -self.scroll, self.viewport.width, height);
        self.root.layout(rect, text, &self.theme);

        let clickable = self.root.clickable_ids();
        self.focused = self.focused.filter(|id| clickable.contains(id));
        self.interaction.pressed = self.interaction.pressed.filter(|id| clickable.contains(id));
        self.update_hover();
    }

    /// Recomputes the hovered element; returns whether it changed.
    fn update_hover(&mut self) -> bool {
        let hovered = self.pointer.and_then(|point| self.root.hit_test(point));
        let changed = hovered != self.interaction.hovered;
        self.interaction.hovered = hovered;
        changed
    }
}

impl<Model: fmt::Debug, Msg> fmt::Debug for Program<Model, Msg> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program")
            .field("model", &self.model)
            .field("viewport", &self.viewport)
            .field("scroll", &self.scroll)
            .finish_non_exhaustive()
    }
}

/// Paints the window background and the tree `root` into `viewport`.
///
/// [`Program::paint`] uses it for the window; backends use it to render a
/// tree without a program (screenshots).
pub fn paint_root<Msg>(
    root: &Element<Msg>,
    viewport: Rect,
    canvas: &mut dyn Canvas,
    theme: &Theme,
    interaction: &Interaction,
) {
    canvas.fill_rect(viewport, 0.0, Fill::Solid(theme.colors.background));
    root.paint(canvas, theme, interaction);
}

/// Returns the element to focus after `current` when moving forwards or
/// `backwards` through `ids`, wrapping around at the ends.
fn next_focus(ids: &[WidgetId], current: Option<WidgetId>, backwards: bool) -> Option<WidgetId> {
    let position = current.and_then(|id| ids.iter().position(|&other| other == id));
    let count = ids.len();
    if count == 0 {
        return None;
    }
    let index = match (position, backwards) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(index), false) => (index + 1) % count,
        (Some(index), true) => (index + count - 1) % count,
    };
    ids.get(index).copied()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::canvas::RecordingCanvas;
    use crate::element::{Draw, Length, State};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Msg {
        Add(u32),
    }

    struct Block;

    impl Draw for Block {
        fn measure(&self, _available: Size, _text: &mut dyn TextMeasure, _theme: &Theme) -> Size {
            Size::new(20.0, 20.0)
        }

        fn paint(&self, rect: Rect, canvas: &mut dyn Canvas, theme: &Theme, _state: State) {
            canvas.fill_rect(rect, 0.0, Fill::Solid(theme.colors.surface));
        }
    }

    /// Two 20x20 buttons in a row ("+1" at x 0..20, "+10" at x 20..40),
    /// above a tall block, so the content is 20 + 400 DIPs high.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "a view takes the model by reference"
    )]
    fn view(_total: &u32) -> Element<Msg> {
        Element::column(vec![
            Element::row(vec![
                Element::leaf(Block).on_click(Msg::Add(1)),
                Element::leaf(Block).on_click(Msg::Add(10)),
            ]),
            Element::leaf(Block).height(Length::Fixed(400.0)),
        ])
    }

    fn program() -> (Program<u32, Msg>, RecordingCanvas) {
        let mut text = RecordingCanvas::new();
        let mut program = Program::new(
            0,
            |total: &mut u32, Msg::Add(amount)| *total += amount,
            view,
            Theme::dark(),
        );
        program.resize(Size::new(100.0, 100.0), &mut text);
        (program, text)
    }

    fn click(program: &mut Program<u32, Msg>, text: &mut RecordingCanvas, point: Point) {
        program.handle(InputEvent::PointerPressed(point), text);
        program.handle(InputEvent::PointerReleased(point), text);
    }

    #[test]
    fn program_click_on_button_updates_model() {
        let (mut program, mut text) = program();

        click(&mut program, &mut text, Point::new(25.0, 5.0));

        assert_eq!(*program.model(), 10);
    }

    #[test]
    fn program_release_outside_pressed_element_does_not_click() {
        let (mut program, mut text) = program();

        program.handle(InputEvent::PointerPressed(Point::new(5.0, 5.0)), &mut text);
        program.handle(
            InputEvent::PointerReleased(Point::new(25.0, 5.0)),
            &mut text,
        );

        assert_eq!(*program.model(), 0);
    }

    #[test]
    fn program_hover_over_button_shows_hand_cursor() {
        let (mut program, mut text) = program();

        let repaint = program.handle(InputEvent::PointerMoved(Point::new(5.0, 5.0)), &mut text);

        assert!(repaint);
        assert_eq!(program.cursor(), Cursor::Hand);
    }

    #[test]
    fn program_pointer_left_resets_cursor() {
        let (mut program, mut text) = program();
        program.handle(InputEvent::PointerMoved(Point::new(5.0, 5.0)), &mut text);

        program.handle(InputEvent::PointerLeft, &mut text);

        assert_eq!(program.cursor(), Cursor::Arrow);
    }

    #[test]
    fn program_tab_then_activate_clicks_focused_element() {
        let (mut program, mut text) = program();

        program.handle(InputEvent::Key(Key::Tab), &mut text);
        program.handle(InputEvent::Key(Key::Tab), &mut text);
        program.handle(InputEvent::Key(Key::Activate), &mut text);

        assert_eq!(*program.model(), 10);
    }

    #[test]
    fn program_back_tab_wraps_to_last_element() {
        let (mut program, mut text) = program();

        program.handle(InputEvent::Key(Key::BackTab), &mut text);
        program.handle(InputEvent::Key(Key::Activate), &mut text);

        assert_eq!(*program.model(), 10);
    }

    #[test]
    fn program_paint_draws_focus_ring_for_focused_element() {
        let (mut program, mut text) = program();
        program.handle(InputEvent::Key(Key::Tab), &mut text);
        let mut canvas = RecordingCanvas::new();

        program.paint(&mut canvas);

        assert!(matches!(
            canvas.calls().last(),
            Some(crate::canvas::DrawCall::StrokeRect { .. })
        ));
    }

    #[test]
    fn program_wheel_scrolls_within_content() {
        let (mut program, mut text) = program();

        program.handle(InputEvent::Wheel { notches: -100.0 }, &mut text);

        assert_eq!(program.scroll(), 320.0);
        assert_eq!(program.root().rect().y, -320.0);
    }

    #[test]
    fn program_wheel_up_at_top_needs_no_repaint() {
        let (mut program, mut text) = program();

        let repaint = program.handle(InputEvent::Wheel { notches: 1.0 }, &mut text);

        assert!(!repaint);
        assert_eq!(program.scroll(), 0.0);
    }

    #[test]
    fn proxy_send_queues_message_and_wakes() {
        let (sender, receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::channel();
        let proxy = Proxy::new(sender, move || {
            let _ = wake_sender.send(());
        });

        let sent = proxy.clone().send(Msg::Add(3));

        assert!(sent);
        assert_eq!(receiver.try_recv(), Ok(Msg::Add(3)));
        assert_eq!(wake_receiver.try_recv(), Ok(()));
    }

    #[test]
    fn proxy_send_after_program_ended_fails() {
        let (sender, receiver) = mpsc::channel::<Msg>();
        drop(receiver);
        let proxy = Proxy::new(sender, || {});

        assert!(!proxy.send(Msg::Add(1)));
    }

    #[test]
    fn next_focus_without_clickable_elements_is_none() {
        assert_eq!(next_focus(&[], None, false), None);
    }
}
